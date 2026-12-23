//! Explicit source input categories and payload-preserving rollback carriers.
//! No DatabaseService commit/count/nested/error policy is implemented here.
use crate::{Error, ErrorOrigin};
use std::{
    fmt,
    future::{Future, Ready, ready},
    marker::PhantomData,
    pin::Pin,
    task::{Context, Poll},
};

pub struct Rollback<T>(T);
impl<T> Rollback<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }
    pub fn result(&self) -> &T {
        &self.0
    }
    pub fn into_result(self) -> T {
        self.0
    }
    pub fn source_class(&self) -> &'static str {
        "Bavix\\Wallet\\Internal\\Exceptions\\TransactionRollbackException"
    }
    pub fn code(&self) -> &'static str {
        "0"
    }
    pub fn origin(&self) -> ErrorOrigin {
        ErrorOrigin::Package
    }
    pub fn previous(&self) -> Option<&Error> {
        None
    }
}
impl<T> fmt::Debug for Rollback<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Rollback(..)")
    }
}
impl<T> fmt::Display for Rollback<T> {
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}
impl<T> std::error::Error for Rollback<T> {}
pub enum TransactionFailure<T> {
    Thrown(Error),
    Rollback(Rollback<T>),
}
impl<T> From<Error> for TransactionFailure<T> {
    fn from(error: Error) -> Self {
        Self::Thrown(error)
    }
}
impl<T> From<Rollback<T>> for TransactionFailure<T> {
    fn from(value: Rollback<T>) -> Self {
        Self::Rollback(value)
    }
}
impl<T> fmt::Debug for TransactionFailure<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Thrown(error) => error.fmt(f),
            Self::Rollback(value) => value.fmt(f),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueDecision {
    Boolean(bool),
    Counted(i64),
    Ordinary,
}
pub trait TransactionValue: Sized {
    type Inspection<'a>: Future<Output = Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_>;
}
pub trait SourceCountable<Out> {
    type CountFuture<'a>: Future<Output = Result<i64, TransactionFailure<Out>>>
    where
        Self: 'a,
        Out: 'a;
    fn source_count<'a>(&'a self) -> Self::CountFuture<'a>
    where
        Out: 'a;
}

pub struct OrdinaryValue<T>(T);
impl<T> OrdinaryValue<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }
    pub fn get(&self) -> &T {
        &self.0
    }
    pub fn into_inner(self) -> T {
        self.0
    }
}
macro_rules! ordinary_value {
    ($($ty:ty),*) => { $(impl TransactionValue for $ty {
        type Inspection<'a> = Ready<Result<ValueDecision, TransactionFailure<Self>>> where Self: 'a;
        fn inspect_value(&self) -> Self::Inspection<'_> { ready(Ok(ValueDecision::Ordinary)) }
    })* };
}
ordinary_value!(
    (),
    String,
    Error,
    i8,
    i16,
    i32,
    i64,
    isize,
    u8,
    u16,
    u32,
    u64,
    usize,
    f32,
    f64
);

impl TransactionValue for &str {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(Ok(ValueDecision::Ordinary))
    }
}
impl<T> TransactionValue for OrdinaryValue<T> {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(Ok(ValueDecision::Ordinary))
    }
}
impl TransactionValue for bool {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(Ok(ValueDecision::Boolean(*self)))
    }
}
impl<T> TransactionValue for Vec<T> {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(
            i64::try_from(self.len())
                .map(ValueDecision::Counted)
                .map_err(|_| Error::exception("outside PHP int64 count domain").into()),
        )
    }
}
impl<T> TransactionValue for &[T] {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(
            i64::try_from(self.len())
                .map(ValueDecision::Counted)
                .map_err(|_| Error::exception("outside PHP int64 count domain").into()),
        )
    }
}

#[doc(hidden)]
pub struct CountInspection<T, F> {
    future: Pin<Box<F>>,
    marker: PhantomData<fn() -> T>,
}
impl<T, F> CountInspection<T, F> {
    fn new(future: F) -> Self {
        Self {
            future: Box::pin(future),
            marker: PhantomData,
        }
    }
}
impl<T, F: Future<Output = Result<i64, TransactionFailure<T>>>> Future for CountInspection<T, F> {
    type Output = Result<ValueDecision, TransactionFailure<T>>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.get_mut()
            .future
            .as_mut()
            .poll(cx)
            .map(|result| result.map(ValueDecision::Counted))
    }
}
pub struct CountedValue<C>(C);
impl<C> CountedValue<C> {
    pub fn new(value: C) -> Self {
        Self(value)
    }
    pub fn get(&self) -> &C {
        &self.0
    }
    pub fn into_inner(self) -> C {
        self.0
    }
}
impl<C> TransactionValue for CountedValue<C>
where
    C: SourceCountable<Self>,
{
    type Inspection<'a>
        = CountInspection<Self, C::CountFuture<'a>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        CountInspection::new(self.0.source_count())
    }
}

#[doc(hidden)]
pub struct NullableInspection<T, F> {
    inner: Option<Pin<Box<F>>>,
    marker: PhantomData<fn() -> T>,
}
impl<T, F: Future<Output = Result<ValueDecision, TransactionFailure<T>>>> Future
    for NullableInspection<T, F>
{
    type Output = Result<ValueDecision, TransactionFailure<Option<T>>>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.get_mut().inner.as_mut() {
            None => Poll::Ready(Ok(ValueDecision::Ordinary)),
            Some(inner) => inner.as_mut().poll(cx).map(|result| {
                result.map_err(|error| match error {
                    TransactionFailure::Thrown(error) => TransactionFailure::Thrown(error),
                    TransactionFailure::Rollback(payload) => {
                        TransactionFailure::Rollback(Rollback::new(Some(payload.into_result())))
                    }
                })
            }),
        }
    }
}
impl<T: TransactionValue> TransactionValue for Option<T> {
    type Inspection<'a>
        = NullableInspection<T, T::Inspection<'a>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        NullableInspection {
            inner: self.as_ref().map(|value| Box::pin(value.inspect_value())),
            marker: PhantomData,
        }
    }
}

impl<T: ?Sized> TransactionValue for std::sync::Arc<T> {
    type Inspection<'a>
        = Ready<Result<ValueDecision, TransactionFailure<Self>>>
    where
        Self: 'a;
    fn inspect_value(&self) -> Self::Inspection<'_> {
        ready(Ok(ValueDecision::Ordinary))
    }
}
