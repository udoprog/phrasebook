use alloc::borrow::Cow;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use core::fmt;

use fluent_bundle::{FluentArgs, FluentValue};

/// The arguments of a message: named [`Value`]s for its variables.
///
/// Build them with [`args!`](crate::args!) for mixed types, [`args()`] for
/// same-typed pairs, or [`Args::with`] and [`Args::set`].
///
/// A variable a message selects a variant on that is passed as a string
/// spelling a plain decimal is formatted as that number, so `"1"` matches
/// `[one]` or `[1]` just as `1` does. See
/// [`Phrases::msg`](crate::Phrases::msg).
///
/// # Examples
///
/// ```
/// use phrasebook_core::{Args, Catalog, Lang, Phrases, Source, args};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "score = { $name } has { $count } points"),
/// ]);
///
/// let phrases = Phrases::from_catalog(&APP);
/// let name = String::from("Ada");
///
/// for args in [
///     args!(count = 3, name = &name),
///     Args::new().with("count", 3).with("name", &name),
///     args([("count", "3"), ("name", "Ada")]),
/// ] {
///     assert_eq!(phrases.msg("score", &args), "Ada has 3 points");
/// }
/// ```
#[derive(Default)]
pub struct Args<'a> {
    pub(crate) inner: FluentArgs<'a>,
}

impl<'a> Args<'a> {
    /// No arguments.
    pub fn new() -> Self {
        Args {
            inner: FluentArgs::new(),
        }
    }

    /// Set the variable `name` to `value`, replacing any earlier value.
    pub fn set(&mut self, name: &'a str, value: impl Into<Value<'a>>) -> &mut Self {
        self.inner.set(name, value.into().inner);
        self
    }

    /// [`Args::set`] by value, for chaining.
    pub fn with(mut self, name: &'a str, value: impl Into<Value<'a>>) -> Self {
        self.set(name, value);
        self
    }

    /// Whether any argument is a string, which is all that the selector
    /// number rule can apply to.
    pub(crate) fn has_strings(&self) -> bool {
        self.inner
            .iter()
            .any(|(_, value)| matches!(value, FluentValue::String(_)))
    }
}

impl fmt::Debug for Args<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.inner.iter()).finish()
    }
}

impl<'a, V> FromIterator<(&'a str, V)> for Args<'a>
where
    V: Into<Value<'a>>,
{
    fn from_iter<I: IntoIterator<Item = (&'a str, V)>>(iter: I) -> Self {
        let mut args = Args::new();

        for (name, value) in iter {
            args.set(name, value);
        }

        args
    }
}

/// Arguments from same-typed `(name, value)` pairs.
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Phrases, Source, args};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "used = { $count } of { $limit }"),
/// ]);
///
/// let args = args([("count", 2), ("limit", 10)]);
/// assert_eq!(Phrases::from_catalog(&APP).msg("used", &args), "2 of 10");
/// ```
///
/// For values of different types, use [`args!`](crate::args!).
pub fn args<'a, V>(pairs: impl IntoIterator<Item = (&'a str, V)>) -> Args<'a>
where
    V: Into<Value<'a>>,
{
    pairs.into_iter().collect()
}

/// Arguments from `name = value` pairs of any types that convert into
/// [`Value`].
///
/// A name is an identifier or a string literal, the latter for Fluent
/// variable names with dashes.
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Phrases, Source, args};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "score = { $name }: { $pts } for { $item-count } items"),
/// ]);
///
/// let name = String::from("Ada");
/// let args = args!(pts = 1.5, name = &name, "item-count" = "3");
/// assert_eq!(Phrases::from_catalog(&APP).msg("score", &args), "Ada: 1.5 for 3 items");
/// ```
#[macro_export]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
macro_rules! args {
    () => { $crate::Args::new() };
    ($($name:tt = $value:expr),+ $(,)?) => {{
        let mut args = $crate::Args::new();
        $(args.set($crate::__args_name!($name), $value);)+
        args
    }};
}

#[doc(hidden)]
#[macro_export]
#[cfg_attr(phrasebook_docsrs, doc(cfg(feature = "std")))]
macro_rules! __args_name {
    ($name:ident) => {
        ::core::stringify!($name)
    };
    ($name:literal) => {
        $name
    };
}

/// The value of a message argument: a number or a string.
///
/// Converts from every integer and float type, `&str`, `&String`, `String`,
/// `Cow<str>` and `Rc<str>`.
///
/// Numbers are `f64`s. An integer beyond ±2^53, where those skip some, is its
/// digits as a string instead: shown exactly, without grouping, and matching no
/// plural category unless selected on through `NUMBER()`, which rounds it.
///
/// ```
/// use phrasebook_core::{Catalog, Lang, Phrases, Source, args};
///
/// static APP: Catalog = Catalog::new("app", &[
///     Source::new(Lang::EN_US, "order = Order { $id }"),
/// ]);
///
/// let text = Phrases::from_catalog(&APP).msg("order", &args!(id = u64::MAX));
/// assert_eq!(text, "Order 18446744073709551615");
/// ```
#[derive(Clone)]
pub struct Value<'a> {
    pub(crate) inner: FluentValue<'a>,
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.inner {
            FluentValue::String(s) => fmt::Debug::fmt(s, f),
            FluentValue::Number(n) => fmt::Debug::fmt(&n.value, f),
            FluentValue::Custom(..) => f.write_str("Custom"),
            FluentValue::None => f.write_str("None"),
            FluentValue::Error => f.write_str("Error"),
        }
    }
}

macro_rules! number {
    ($($ty:ty),* $(,)?) => {
        $(
            impl From<$ty> for Value<'_> {
                #[inline]
                fn from(value: $ty) -> Self {
                    Value { inner: FluentValue::from(value) }
                }
            }

            impl From<&$ty> for Value<'_> {
                #[inline]
                fn from(value: &$ty) -> Self {
                    Value { inner: FluentValue::from(*value) }
                }
            }
        )*
    };
}

number!(i8, i16, i32, u8, u16, u32, f32, f64);

/// The largest magnitude up to which an `f64` has every integer.
const MAX_EXACT: u64 = 1 << f64::MANTISSA_DIGITS;

macro_rules! large_number {
    ($($ty:ty),* $(,)?) => {
        $(
            impl From<$ty> for Value<'_> {
                #[inline]
                fn from(value: $ty) -> Self {
                    let exact = i64::try_from(value).is_ok_and(|v| v.unsigned_abs() <= MAX_EXACT);

                    Value {
                        inner: if exact {
                            FluentValue::from(value)
                        } else {
                            FluentValue::from(value.to_string())
                        },
                    }
                }
            }

            impl From<&$ty> for Value<'_> {
                #[inline]
                fn from(value: &$ty) -> Self {
                    Value::from(*value)
                }
            }
        )*
    };
}

large_number!(i64, i128, isize, u64, u128, usize);

/// The nearest `f64` to an integer spelled as [`Value`] does one that an `f64`
/// may not have.
pub(crate) fn large_integer(digits: &str) -> Option<f64> {
    let magnitude = digits.strip_prefix('-').unwrap_or(digits);

    if magnitude.is_empty() || !magnitude.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    let number = digits.parse::<f64>().ok()?;
    (number.abs() >= MAX_EXACT as f64).then_some(number)
}

impl<'a> From<&'a str> for Value<'a> {
    #[inline]
    fn from(value: &'a str) -> Self {
        Value {
            inner: FluentValue::from(value),
        }
    }
}

impl<'a> From<&'a String> for Value<'a> {
    #[inline]
    fn from(value: &'a String) -> Self {
        Value {
            inner: FluentValue::from(value.as_str()),
        }
    }
}

impl From<String> for Value<'_> {
    #[inline]
    fn from(value: String) -> Self {
        Value {
            inner: FluentValue::from(value),
        }
    }
}

impl<'a> From<Cow<'a, str>> for Value<'a> {
    #[inline]
    fn from(value: Cow<'a, str>) -> Self {
        Value {
            inner: FluentValue::String(value),
        }
    }
}

impl From<Rc<str>> for Value<'_> {
    #[inline]
    fn from(value: Rc<str>) -> Self {
        Value {
            inner: FluentValue::from(String::from(&*value)),
        }
    }
}

impl<'a> From<&'a Rc<str>> for Value<'a> {
    #[inline]
    fn from(value: &'a Rc<str>) -> Self {
        Value {
            inner: FluentValue::from(&**value),
        }
    }
}
