// UNREGISTERED, UNCOMPILED control-only prototype. No application observer API.
// Intended future module: tests/php_parity/basket_observation_feasibility_checks.rs.
// Existing php_parity root already owns crate::support; do not import it twice.
use jwallet::basket::{BasketKey, ItemDto, ItemDtoContract};
use serde_json::{Value, json};
use std::cell::Cell;
use std::sync::{Arc, Mutex};

type Entry<'p> = (BasketKey, Arc<dyn ItemDtoContract + 'p>);

#[derive(Debug, PartialEq)]
enum ProjectionError {
    UnknownItem,
    InvalidArrayCarrier,
    UnsupportedScalar,
}

// This container is eligible for app/static storage: serialized owned data only.
// The case-local registry below is deliberately NOT put into this container.
#[derive(Default)]
struct SerializedRecorder {
    events: Mutex<Vec<Value>>,
}

impl SerializedRecorder {
    fn push(&self, actual: Value) {
        self.events.lock().unwrap().push(actual);
    }

    fn snapshot(&self) -> Vec<Value> {
        self.events.lock().unwrap().clone()
    }
}

#[derive(Default)]
struct LocalRegistry<'p> {
    retained: Vec<Arc<ItemDto<'p>>>,
}

fn reference_value(id: usize) -> Value {
    json!({"type":"object","value":{"reference":{"type":"int","value":id.to_string()}}})
}

impl<'p> LocalRegistry<'p> {
    // The signature witnesses the actual concrete constructor result type.
    // No Any, type_name, DTO Clone/Debug or 'static bound is introduced.
    fn witness(
        &mut self,
        recorder: &SerializedRecorder,
        construct: impl FnOnce() -> Arc<ItemDto<'p>>,
    ) -> Arc<ItemDto<'p>> {
        let actual = construct();
        let id = match self
            .retained
            .iter()
            .position(|known| Arc::ptr_eq(known, &actual))
        {
            Some(id) => id,
            None => {
                let id = self.retained.len();
                self.retained.push(Arc::clone(&actual));
                id
            }
        };
        recorder.push(json!({
            "kind":"constructor-reference",
            "actual":reference_value(id),
            // Local diagnostic only, excluded from any cross-runtime equality.
            "local_address":format!("{:p}", Arc::as_ptr(&actual)),
        }));
        actual
    }

    fn reference(&self, actual: &Arc<dyn ItemDtoContract + 'p>) -> Result<Value, ProjectionError> {
        for (id, known) in self.retained.iter().enumerate() {
            // Clone only the actual Arc handle, then erase its DTO type.
            let erased: Arc<dyn ItemDtoContract + 'p> = known.clone();
            if Arc::ptr_eq(&erased, actual) {
                return Ok(reference_value(id));
            }
        }
        Err(ProjectionError::UnknownItem)
    }

    fn current(&self, actual: Option<&Entry<'p>>) -> Result<Value, ProjectionError> {
        match actual {
            Some(entry) => self.reference(&entry.1),
            // Contextual PHP current/next sentinel, NOT general Option mapping.
            None => Ok(json!({"type":"bool","value":false})),
        }
    }
}

fn checkpoint_current<'v, 'p>(
    registry: &LocalRegistry<'p>,
    recorder: &SerializedRecorder,
    actual: Option<&'v Entry<'p>>,
) -> Option<&'v Entry<'p>> {
    let projected = registry
        .current(actual)
        .expect("actual DTO must be witnessed");
    recorder.push(projected);
    actual
}

fn key_value(actual: &BasketKey) -> Value {
    match actual {
        BasketKey::Integer(value) => json!({"type":"int","value":value.to_string()}),
        BasketKey::Text(value) => json!({"type":"string","value":value}),
    }
}

// Intended ONLY for the existing key place under native assert_eq!, which
// borrows &$left. No general temporary/rvalue lifetime promise is made.
macro_rules! checkpoint_key_place {
    ($recorder:expr, $place:expr) => {
        *{
            let actual = &$place;
            $recorder.push(key_value(actual));
            actual
        }
    };
}

fn primitive(actual: &Value) -> Result<Value, ProjectionError> {
    match actual {
        Value::Null => Ok(json!({"type":"null"})),
        Value::Bool(value) => Ok(json!({"type":"bool","value":value})),
        Value::String(value) => Ok(json!({"type":"string","value":value})),
        Value::Number(value) => value
            .as_i64()
            .map(|value| json!({"type":"int","value":value.to_string()}))
            .ok_or(ProjectionError::UnsupportedScalar),
        Value::Array(values) => {
            let projected: Result<Vec<_>, _> = values.iter().map(primitive).collect();
            Ok(json!({"type":"array","value":projected?}))
        }
        Value::Object(values) if values.is_empty() => Ok(json!({"type":"array","value":[]})),
        Value::Object(values) => {
            // Finite string-key fixture mapping, not PHP numeric-key coercion.
            let mut entries = Vec::new();
            for (key, value) in values {
                entries.push(json!({
                    "key":{"type":"string","value":key},
                    "value":primitive(value)?,
                }));
            }
            Ok(json!({"type":"map","value":entries}))
        }
    }
}

fn metadata(actual: &Value) -> Result<Value, ProjectionError> {
    match actual {
        Value::Array(_) | Value::Object(_) => primitive(actual),
        _ => Err(ProjectionError::InvalidArrayCarrier),
    }
}

fn extra(actual: &Option<Value>) -> Result<Value, ProjectionError> {
    match actual {
        None => Ok(json!({"type":"null"})),
        Some(value) => metadata(value),
    }
}

#[test]
fn typed_constructor_witness_forwards_once_and_preserves_actual_allocations() {
    let item = crate::support::items::Item::new();
    let mut registry = LocalRegistry::default(); // Declared AFTER the product.
    let recorder = SerializedRecorder::default();
    let calls = Cell::new(0);
    let first = registry.witness(&recorder, || {
        calls.set(calls.get() + 1);
        Arc::new(ItemDto::new(&item, 24, None, None))
    });
    let same_allocation = Arc::clone(&first);
    let second = registry.witness(&recorder, || {
        calls.set(calls.get() + 1);
        Arc::new(ItemDto::new(&item, 24, None, None))
    });
    let erased_first: Arc<dyn ItemDtoContract + '_> = first;
    let erased_alias: Arc<dyn ItemDtoContract + '_> = same_allocation;
    let erased_second: Arc<dyn ItemDtoContract + '_> = second;
    assert_eq!(calls.get(), 2);
    assert!(Arc::ptr_eq(&erased_first, &erased_alias));
    assert!(!Arc::ptr_eq(&erased_first, &erased_second));
    assert_eq!(registry.reference(&erased_first), Ok(reference_value(0)));
    assert_eq!(registry.reference(&erased_alias), Ok(reference_value(0)));
    assert_eq!(registry.reference(&erased_second), Ok(reference_value(1)));
}

#[test]
fn registry_keeps_allocation_live_but_only_serialized_data_escapes_product_scope() {
    let recorder = {
        let item = crate::support::items::Item::new();
        let mut registry = LocalRegistry::default();
        let recorder = Arc::new(SerializedRecorder::default());
        let actual = registry.witness(&recorder, || Arc::new(ItemDto::new(&item, 24, None, None)));
        let weak = Arc::downgrade(&actual);
        drop(actual);
        assert!(weak.upgrade().is_some());
        drop(registry);
        assert!(weak.upgrade().is_none());
        recorder // Contains no Weak, Arc<DTO>, product reference or raw pointer.
    };
    fn require_owned_send_sync<T: Send + Sync + 'static>(_: &T) {}
    require_owned_send_sync(recorder.as_ref());
    assert_eq!(recorder.snapshot().len(), 1);
}

#[test]
fn unknown_returned_referent_rejects_even_with_identical_quantity() {
    let item = crate::support::items::Item::new();
    let mut registry = LocalRegistry::default();
    let recorder = SerializedRecorder::default();
    let known = registry.witness(&recorder, || Arc::new(ItemDto::new(&item, 24, None, None)));
    let unknown: Arc<dyn ItemDtoContract + '_> = Arc::new(ItemDto::new(&item, 24, None, None));
    let erased_known: Arc<dyn ItemDtoContract + '_> = known;
    assert_eq!(registry.reference(&erased_known), Ok(reference_value(0)));
    assert_eq!(
        registry.reference(&unknown),
        Err(ProjectionError::UnknownItem)
    );
}

#[test]
fn noncopy_key_place_is_borrowed_once_under_unchanged_native_equality() {
    let item = crate::support::items::Item::new();
    let dto: Arc<dyn ItemDtoContract + '_> = Arc::new(ItemDto::new(&item, 24, None, None));
    let entries = [(BasketKey::Text("code".to_owned()), dto)];
    let current = entries.first();
    let recorder = SerializedRecorder::default();
    let place_calls = Cell::new(0);
    let expected_calls = Cell::new(0);
    fn counted<'v, 'p>(calls: &Cell<usize>, actual: &'v Entry<'p>) -> &'v Entry<'p> {
        calls.set(calls.get() + 1);
        actual
    }
    assert_eq!(
        checkpoint_key_place!(recorder, counted(&place_calls, current.unwrap()).0),
        {
            expected_calls.set(expected_calls.get() + 1);
            BasketKey::Text("code".to_owned())
        }
    );
    assert_eq!(place_calls.get(), 1);
    assert_eq!(expected_calls.get(), 1);
    assert_eq!(current.unwrap().0, BasketKey::Text("code".to_owned()));
    assert_eq!(
        recorder.snapshot(),
        vec![json!({"type":"string","value":"code"})]
    );
}

#[test]
fn wrong_key_is_recorded_and_still_fails_the_native_assertion() {
    let item = crate::support::items::Item::new();
    let dto: Arc<dyn ItemDtoContract + '_> = Arc::new(ItemDto::new(&item, 24, None, None));
    let entries = [(BasketKey::Integer(7), dto)];
    let current = entries.first();
    let recorder = SerializedRecorder::default();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert_eq!(
            checkpoint_key_place!(recorder, current.unwrap().0),
            BasketKey::Integer(0)
        );
    }));
    assert!(caught.is_err());
    assert_eq!(current.unwrap().0, BasketKey::Integer(7));
    assert_eq!(recorder.snapshot(), vec![json!({"type":"int","value":"7"})]);
}

#[test]
fn option_checkpoint_precedes_original_is_some_and_preserves_actual_references() {
    let item = crate::support::items::Item::new();
    let mut registry = LocalRegistry::default();
    let bindings = SerializedRecorder::default();
    let first = registry.witness(&bindings, || Arc::new(ItemDto::new(&item, 24, None, None)));
    let second = registry.witness(&bindings, || Arc::new(ItemDto::new(&item, 26, None, None)));
    let first: Arc<dyn ItemDtoContract + '_> = first;
    let second: Arc<dyn ItemDtoContract + '_> = second;
    let entries = [
        (BasketKey::Integer(0), first),
        (BasketKey::Integer(1), second),
    ];
    let recorder = SerializedRecorder::default();
    let mut cursor = entries.iter();
    let current = cursor.next();
    assert!(checkpoint_current(&registry, &recorder, current).is_some());
    assert!(Arc::ptr_eq(&current.unwrap().1, &entries[0].1));
    assert_eq!(current.unwrap().0, BasketKey::Integer(0));
    let current = cursor.next();
    assert!(checkpoint_current(&registry, &recorder, current).is_some());
    assert!(Arc::ptr_eq(&current.unwrap().1, &entries[1].1));
    let absent = cursor.next();
    assert!(!checkpoint_current(&registry, &recorder, absent).is_some());
    assert!(absent.is_none());
    assert_eq!(
        recorder.snapshot(),
        vec![
            reference_value(0),
            reference_value(1),
            json!({"type":"bool","value":false})
        ]
    );
}

#[test]
fn extra_absence_empty_and_present_json_null_do_not_collapse() {
    assert_eq!(extra(&None), Ok(json!({"type":"null"})));
    assert_eq!(
        extra(&Some(json!([]))),
        Ok(json!({"type":"array","value":[]}))
    );
    let present_null = Some(Value::Null);
    assert!(present_null.is_some());
    assert_eq!(
        extra(&present_null),
        Err(ProjectionError::InvalidArrayCarrier)
    );
    assert!(present_null.is_some());
}

#[test]
fn selected_metadata_uses_existing_array_map_and_strict_scalar_schema() {
    assert_eq!(metadata(&json!([])), Ok(json!({"type":"array","value":[]})));
    assert_eq!(
        metadata(&json!({"hello":"world"})),
        Ok(json!({"type":"map","value":[
            {"key":{"type":"string","value":"hello"},"value":{"type":"string","value":"world"}}
        ]}))
    );
    assert_eq!(
        metadata(&json!([false, 0, null])),
        Ok(json!({"type":"array","value":[
            {"type":"bool","value":false},{"type":"int","value":"0"},{"type":"null"}
        ]}))
    );
    assert_eq!(
        metadata(&Value::Null),
        Err(ProjectionError::InvalidArrayCarrier)
    );
}
