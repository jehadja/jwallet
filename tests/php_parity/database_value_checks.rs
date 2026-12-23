//! Public input-category and opaque ownership controls; no wallet policy credit.
use jwallet::database::{
    CountedValue, OrdinaryValue, SourceCountable, TransactionFailure, TransactionValue,
    ValueDecision,
};
use std::{
    cell::Cell,
    future::{Future, Ready, ready},
    rc::Rc,
    task::{Context, Poll, Waker},
};

fn immediate<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("built-in input classification must be ready"),
    }
}
#[test]
fn integer_zero_is_ordinary_while_boolean_false_keeps_its_source_tag() {
    macro_rules! ordinary { ($($value:expr),+ $(,)?) => { $(
        assert_eq!(immediate(($value).inspect_value()).unwrap(), ValueDecision::Ordinary);
    )+ }; }
    ordinary!(
        0_i8,
        0_i16,
        0_i32,
        0_i64,
        0_isize,
        0_u8,
        0_u16,
        0_u32,
        0_u64,
        0_usize,
        i64::MIN,
        i64::MAX
    );
    assert_eq!(
        immediate(false.inspect_value()).unwrap(),
        ValueDecision::Boolean(false)
    );
}
#[test]
fn float_zero_is_ordinary_and_is_not_false() {
    assert_eq!(
        immediate(0.0_f32.inspect_value()).unwrap(),
        ValueDecision::Ordinary
    );
    assert_eq!(
        immediate(0.0_f64.inspect_value()).unwrap(),
        ValueDecision::Ordinary
    );
    assert_eq!(
        immediate((-0.0_f64).inspect_value()).unwrap(),
        ValueDecision::Ordinary
    );
    assert_eq!(
        immediate(false.inspect_value()).unwrap(),
        ValueDecision::Boolean(false)
    );
}

struct NonCloneBorrowed<'a> {
    label: &'a str,
    identity: Rc<()>,
    drops: Rc<Cell<usize>>,
}
impl Drop for NonCloneBorrowed<'_> {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}
#[test]
fn public_ordinary_wrapper_keeps_borrowed_non_clone_local_payload() {
    let label = String::from("borrowed ordinary object");
    let identity = Rc::new(());
    let drops = Rc::new(Cell::new(0));
    let wrapped = OrdinaryValue::new(NonCloneBorrowed {
        label: label.as_str(),
        identity: identity.clone(),
        drops: drops.clone(),
    });
    assert!(Rc::ptr_eq(&wrapped.get().identity, &identity));
    assert_eq!(wrapped.get().label.as_ptr(), label.as_ptr());
    assert_eq!(
        immediate(wrapped.inspect_value()).unwrap(),
        ValueDecision::Ordinary
    );
    let actual = wrapped.into_inner();
    assert!(Rc::ptr_eq(&actual.identity, &identity));
    assert_eq!(actual.label.as_ptr(), label.as_ptr());
    assert_eq!(drops.get(), 0);
    drop(actual);
    assert_eq!(drops.get(), 1);
}
struct BorrowedCounter<'a> {
    actual: NonCloneBorrowed<'a>,
    calls: Rc<Cell<usize>>,
}
impl<'v> SourceCountable<CountedValue<BorrowedCounter<'v>>> for BorrowedCounter<'v> {
    type CountFuture<'a>
        = Ready<Result<i64, TransactionFailure<CountedValue<BorrowedCounter<'v>>>>>
    where
        Self: 'a,
        CountedValue<BorrowedCounter<'v>>: 'a;
    fn source_count<'a>(&'a self) -> Self::CountFuture<'a>
    where
        CountedValue<BorrowedCounter<'v>>: 'a,
    {
        self.calls.set(self.calls.get() + 1);
        ready(Ok(-1))
    }
}
#[test]
fn public_counted_wrapper_keeps_actual_payload_and_signed_count() {
    let label = String::from("borrowed countable object");
    let identity = Rc::new(());
    let drops = Rc::new(Cell::new(0));
    let calls = Rc::new(Cell::new(0));
    let wrapped = CountedValue::new(BorrowedCounter {
        actual: NonCloneBorrowed {
            label: label.as_str(),
            identity: identity.clone(),
            drops: drops.clone(),
        },
        calls: calls.clone(),
    });
    assert!(Rc::ptr_eq(&wrapped.get().actual.identity, &identity));
    assert_eq!(wrapped.get().actual.label.as_ptr(), label.as_ptr());
    assert_eq!(
        immediate(wrapped.inspect_value()).unwrap(),
        ValueDecision::Counted(-1)
    );
    assert_eq!(calls.get(), 1);
    let actual = wrapped.into_inner();
    assert!(Rc::ptr_eq(&actual.actual.identity, &identity));
    assert_eq!(actual.actual.label.as_ptr(), label.as_ptr());
    assert_eq!(drops.get(), 0);
    drop(actual);
    assert_eq!(drops.get(), 1);
}
