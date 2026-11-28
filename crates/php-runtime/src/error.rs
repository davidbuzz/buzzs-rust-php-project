// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// Licensed under the BSD-3-Clause, the license PHP master uses; see LICENSE.
//! What the runtime reports and what it asks of the VM: [`RuntimeError`]
//! (a throwable or a fatal error on its way up), [`ErrorLevel`] and
//! [`Diagnostic`] (`E_WARNING` and friends, `Zend/zend_errors.h`), and
//! [`RuntimeContext`], the hooks through which the runtime reaches the
//! executor: diagnostics, `precision`, and the object handlers of
//! `Zend/zend_object_handlers.h`.
//!
//! Nothing here is on a hot path. Errors are built only when they are
//! raised; the success path of every runtime function is a plain `Ok`.
//! A context that implements only [`RuntimeContext::diagnostic`] gets
//! [`PlainObject`] behaviour for every object hook, which is what a run
//! without a VM (the runtime's own tests) needs.

use crate::array::{ArrayKey, ZArray};
use crate::plain::PlainObject;
use crate::serialize::{EnumCaseLookup, SerializedObject};
use crate::string::ZStr;
use crate::value::{Obj, Value};

/// The result of a runtime operation.
pub type RtResult<T> = Result<T, RuntimeError>;

/// An error that stops the operation: a PHP `Throwable` to be thrown by the
/// VM, or a fatal error.
#[derive(Debug, Clone)]
pub enum RuntimeError {
    /// `Error`.
    Error(String),
    /// `TypeError`.
    TypeError(String),
    /// `ValueError`.
    ValueError(String),
    /// `ArithmeticError`.
    ArithmeticError(String),
    /// `DivisionByZeroError`.
    DivisionByZeroError(String),
    /// `ArgumentCountError`.
    ArgumentCountError(String),
    /// A throwable of the named class.
    Custom {
        /// The class to instantiate.
        class: ZStr,
        /// Its message.
        message: String,
    },
    /// An exception object that is already thrown.
    Thrown(Value),
    /// `E_ERROR`: the script ends. An empty message means it was already
    /// reported.
    Fatal(String),
}

impl RuntimeError {
    /// The message, for the variants that carry one.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        match self {
            RuntimeError::Error(m)
            | RuntimeError::TypeError(m)
            | RuntimeError::ValueError(m)
            | RuntimeError::ArithmeticError(m)
            | RuntimeError::DivisionByZeroError(m)
            | RuntimeError::ArgumentCountError(m)
            | RuntimeError::Fatal(m)
            | RuntimeError::Custom { message: m, .. } => Some(m),
            RuntimeError::Thrown(_) => None,
        }
    }

    /// The class of a variant that names one of the engine's own error
    /// classes (`Error`, `TypeError`, ...); `Error` for the others, which
    /// carry their class or object.
    #[must_use]
    pub fn builtin_class(&self) -> &'static str {
        match self {
            RuntimeError::TypeError(_) => "TypeError",
            RuntimeError::ValueError(_) => "ValueError",
            RuntimeError::ArithmeticError(_) => "ArithmeticError",
            RuntimeError::DivisionByZeroError(_) => "DivisionByZeroError",
            RuntimeError::ArgumentCountError(_) => "ArgumentCountError",
            _ => "Error",
        }
    }

    /// [`class_name`](Self::class_name), owned.
    #[must_use]
    pub fn exception_class(&self) -> Option<String> {
        self.class_name().map(str::to_string)
    }

    /// The PHP class the VM throws for this error; `None` for a fatal error
    /// and for an object that is already thrown.
    #[must_use]
    pub fn class_name(&self) -> Option<&str> {
        match self {
            RuntimeError::Error(_) => Some("Error"),
            RuntimeError::TypeError(_) => Some("TypeError"),
            RuntimeError::ValueError(_) => Some("ValueError"),
            RuntimeError::ArithmeticError(_) => Some("ArithmeticError"),
            RuntimeError::DivisionByZeroError(_) => Some("DivisionByZeroError"),
            RuntimeError::ArgumentCountError(_) => Some("ArgumentCountError"),
            RuntimeError::Custom { class, .. } => std::str::from_utf8(class.as_bytes()).ok(),
            RuntimeError::Thrown(_) | RuntimeError::Fatal(_) => None,
        }
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.class_name(), self.message()) {
            (Some(c), Some(m)) => write!(f, "{c}: {m}"),
            (None, Some(m)) => write!(f, "Fatal error: {m}"),
            _ => f.write_str("uncaught exception"),
        }
    }
}

impl std::error::Error for RuntimeError {}

/// `E_*`: the level of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorLevel {
    /// `E_ERROR`.
    Error,
    /// `E_WARNING`.
    Warning,
    /// `E_NOTICE`.
    Notice,
    /// `E_DEPRECATED`.
    Deprecated,
    /// `E_RECOVERABLE_ERROR`.
    RecoverableError,
    /// `E_USER_ERROR`.
    UserError,
    /// `E_USER_WARNING`.
    UserWarning,
    /// `E_USER_NOTICE`.
    UserNotice,
    /// `E_USER_DEPRECATED`.
    UserDeprecated,
}

impl ErrorLevel {
    /// The `E_*` bit.
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            ErrorLevel::Error => 1,
            ErrorLevel::Warning => 2,
            ErrorLevel::Notice => 8,
            ErrorLevel::UserError => 256,
            ErrorLevel::UserWarning => 512,
            ErrorLevel::UserNotice => 1024,
            ErrorLevel::RecoverableError => 4096,
            ErrorLevel::Deprecated => 8192,
            ErrorLevel::UserDeprecated => 16384,
        }
    }

    /// The label PHP prints before the message (`Warning`, `Notice`, ...).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            ErrorLevel::Error | ErrorLevel::UserError => "Fatal error",
            ErrorLevel::RecoverableError => "Recoverable fatal error",
            ErrorLevel::Warning | ErrorLevel::UserWarning => "Warning",
            ErrorLevel::Notice | ErrorLevel::UserNotice => "Notice",
            ErrorLevel::Deprecated | ErrorLevel::UserDeprecated => "Deprecated",
        }
    }
}

/// One reported diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Its level.
    pub level: ErrorLevel,
    /// Its text, without the level label or the location.
    pub message: String,
}

/// The binary and unary operators objects can overload (`do_operation`) and
/// error messages name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Mod,
    /// `**`
    Pow,
    /// `.`
    Concat,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `|`
    BitOr,
    /// `&`
    BitAnd,
    /// `^`
    BitXor,
    /// `~`
    BitNot,
    /// `xor`
    BoolXor,
    /// `!`
    BoolNot,
}

impl BinaryOp {
    /// The operator as written in PHP source.
    #[must_use]
    pub const fn sigil(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Pow => "**",
            BinaryOp::Concat => ".",
            BinaryOp::ShiftLeft => "<<",
            BinaryOp::ShiftRight => ">>",
            BinaryOp::BitOr => "|",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitXor => "^",
            BinaryOp::BitNot => "~",
            BinaryOp::BoolXor => "xor",
            BinaryOp::BoolNot => "!",
        }
    }
}

/// The type a `cast_object` handler is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CastTarget {
    /// `IS_NULL`
    Null,
    /// `_IS_BOOL`
    Bool,
    /// `IS_LONG`
    Int,
    /// `IS_DOUBLE`
    Float,
    /// `_IS_NUMBER`
    Number,
    /// `IS_STRING`
    String,
    /// `IS_ARRAY`
    Array,
}

impl CastTarget {
    /// `zend_get_type_by_const`: the type as "could not be converted to"
    /// messages name it.
    #[must_use]
    pub const fn type_name(self) -> &'static str {
        match self {
            CastTarget::Null => "null",
            CastTarget::Bool => "bool",
            CastTarget::Int => "int",
            CastTarget::Float => "float",
            CastTarget::Number => "number",
            CastTarget::String => "string",
            CastTarget::Array => "array",
        }
    }
}

/// `zend_prop_purpose`: why an object's properties are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PropertyPurpose {
    /// `var_dump()`, `print_r()`.
    Debug,
    /// `(array)`.
    ArrayCast,
    /// `serialize()`.
    Serialize,
    /// `var_export()`.
    VarExport,
    /// `json_encode()`.
    Json,
    /// `get_object_vars()`.
    GetObjectVars,
}

/// What kind of object a dump describes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    /// An ordinary object; a lazy one that is not initialised yet is
    /// printed with this prefix (`lazy ghost `, `lazy proxy `).
    Regular {
        /// What `var_dump()` writes before `object(`.
        lazy_prefix: &'static str,
    },
    /// `stdClass`, which `var_export()` writes as `(object) array(...)`.
    StdClass,
    /// An enum case.
    Enum {
        /// The case's name.
        case_name: ZStr,
        /// `int` or `string` for a backed enum.
        backing_type: Option<&'static str>,
        /// Whether the class has a `__debugInfo()`.
        has_debug_info: bool,
    },
}

/// One property as a dumper sees it.
#[derive(Debug, Clone)]
pub enum PropertySlot {
    /// An initialised property.
    Value(Value),
    /// A typed property that is not initialised yet; its type's name.
    Uninitialized(ZStr),
}

/// What `var_dump()` and friends need to know about an object.
#[derive(Debug, Clone)]
pub struct ObjectDump {
    /// Its kind.
    pub kind: ObjectKind,
    /// The properties, under their mangled names, in order; `None` when the
    /// object has no property table to show.
    pub properties: Option<Vec<(ArrayKey, PropertySlot)>>,
}

/// What the runtime needs from the executor.
///
/// Only [`diagnostic`](Self::diagnostic) must be implemented. The object
/// hooks default to what a [`PlainObject`] does and to "not supported" for
/// any other object.
pub trait RuntimeContext {
    /// Reports a diagnostic. An error handler may throw: then the error
    /// comes back and the operation stops.
    ///
    /// # Errors
    ///
    /// What the handler threw.
    fn diagnostic(&mut self, level: ErrorLevel, message: &str) -> RtResult<()>;

    /// The `precision` ini setting.
    fn precision(&self) -> i64 {
        14
    }

    /// The `serialize_precision` ini setting.
    fn serialize_precision(&self) -> i64 {
        -1
    }

    /// The `cast_object` handler: `None` when the object cannot be cast.
    ///
    /// # Errors
    ///
    /// What `__toString()` threw.
    fn cast_object(&mut self, _obj: &Obj, target: CastTarget) -> RtResult<Option<Value>> {
        // `zend_std_cast_object_tostring` without a `__toString()`: an
        // object is `true`, and nothing else.
        Ok(matches!(target, CastTarget::Bool).then_some(Value::Bool(true)))
    }

    /// The `do_operation` handler: `None` when the operands do not overload
    /// the operator.
    ///
    /// # Errors
    ///
    /// What the handler threw.
    fn do_operation(
        &mut self,
        _op: BinaryOp,
        _op1: &Value,
        _op2: &Value,
    ) -> RtResult<Option<Value>> {
        Ok(None)
    }

    /// The `compare` handler of two values of which one is an object
    /// (`zend_std_compare_objects`); two distinct objects are uncomparable.
    ///
    /// # Errors
    ///
    /// What a cast handler threw.
    fn compare_objects(&mut self, op1: &Value, op2: &Value) -> RtResult<i32> {
        crate::ops::std_compare_objects(self, op1, op2, |_, _, _| Ok(1))
    }

    /// The `count_elements` handler: `None` when the object is not countable.
    ///
    /// # Errors
    ///
    /// What `count()` threw.
    fn count_object(&mut self, _obj: &Obj) -> RtResult<Option<i64>> {
        Ok(None)
    }

    /// `get_properties_for`: the property table for `purpose`.
    ///
    /// # Errors
    ///
    /// What a magic method threw.
    fn object_properties(
        &mut self,
        obj: &Obj,
        _purpose: PropertyPurpose,
    ) -> RtResult<Option<ZArray>> {
        Ok(obj.downcast_ref::<PlainObject>().map(PlainObject::props))
    }

    /// What a dumper prints of the object.
    ///
    /// # Errors
    ///
    /// What `__debugInfo()` threw.
    fn object_dump(&mut self, obj: &Obj, _purpose: PropertyPurpose) -> RtResult<ObjectDump> {
        let Some(plain) = obj.downcast_ref::<PlainObject>() else {
            return Ok(ObjectDump {
                kind: ObjectKind::Regular { lazy_prefix: "" },
                properties: None,
            });
        };
        let kind = if obj.class_name() == "stdClass" {
            ObjectKind::StdClass
        } else {
            ObjectKind::Regular { lazy_prefix: "" }
        };
        let properties = plain
            .props()
            .iter()
            .map(|(k, v)| (k.clone(), PropertySlot::Value(v.clone())))
            .collect();
        Ok(ObjectDump {
            kind,
            properties: Some(properties),
        })
    }

    /// Reads a property (`read_property`): `None` when it does not exist.
    ///
    /// # Errors
    ///
    /// What `__get()` threw.
    fn property_read(&mut self, obj: &Obj, name: &ZStr) -> RtResult<Option<Value>> {
        Ok(obj
            .downcast_ref::<PlainObject>()
            .and_then(|p| p.props().get_str(name).cloned()))
    }

    /// Writes a property (`write_property`).
    ///
    /// # Errors
    ///
    /// What `__set()` threw.
    fn property_write(&mut self, obj: &Obj, name: &ZStr, value: Value) -> RtResult<()> {
        if let Some(p) = obj.downcast_ref::<PlainObject>() {
            p.write(name, value);
        }
        Ok(())
    }

    /// Whether the object is an enum case.
    fn is_enum(&mut self, _obj: &Obj) -> bool {
        false
    }

    /// Whether the object is a `Closure`.
    fn is_closure(&mut self, _obj: &Obj) -> bool {
        false
    }

    /// A new `stdClass` with these properties (`(object)` casts).
    ///
    /// # Errors
    ///
    /// When objects cannot be created here.
    fn create_std_object(&mut self, props: ZArray) -> RtResult<Value> {
        Ok(Value::Object(PlainObject::create("stdClass", props)))
    }

    /// How `serialize()` writes the object.
    ///
    /// # Errors
    ///
    /// What `__serialize()` or `__sleep()` threw.
    fn serialize_object(&mut self, obj: &Obj) -> RtResult<SerializedObject> {
        let class = obj.class_name();
        match obj.downcast_ref::<PlainObject>() {
            Some(p) => Ok(match p.custom_data() {
                Some(data) => SerializedObject::Custom { class, data },
                None => SerializedObject::Object {
                    class,
                    props: p.props(),
                },
            }),
            None => Ok(SerializedObject::Object {
                class,
                props: ZArray::new(),
            }),
        }
    }

    /// `unserialize()` of an `O:` record, first step: an instance of
    /// `class` without its properties (back references need it to exist
    /// before they are read).
    ///
    /// # Errors
    ///
    /// What the autoloader threw, or that the class cannot be unserialized.
    fn unserialize_object_create(&mut self, class: &ZStr) -> RtResult<Value> {
        Ok(Value::Object(PlainObject::create(
            class.clone(),
            ZArray::new(),
        )))
    }

    /// `unserialize()` of an `O:` record, second step: the properties are
    /// read; `__unserialize()` or `__wakeup()` runs.
    ///
    /// # Errors
    ///
    /// What the magic method threw.
    fn unserialize_object_finish(&mut self, obj: &Value, props: ZArray) -> RtResult<()> {
        if let Some(p) = obj
            .as_object()
            .and_then(|o| o.downcast_ref::<PlainObject>())
        {
            // Property names are strings (`O:8:"stdClass":1:{i:0;i:1;}`
            // reads back as `s:1:"0"`).
            p.set_props(ZArray::from_table(props.to_proptable()));
        }
        Ok(())
    }

    /// `unserialize()` of a `C:` record: `Serializable::unserialize($data)`.
    ///
    /// # Errors
    ///
    /// What the method threw.
    fn unserialize_custom(&mut self, class: &ZStr, data: &[u8]) -> RtResult<Value> {
        let obj = PlainObject::create(class.clone(), ZArray::new());
        if let Some(p) = obj.downcast_ref::<PlainObject>() {
            p.set_custom_data(Some(data.to_vec()));
        }
        Ok(Value::Object(obj))
    }

    /// `unserialize()` of an `E:` record: what `class::case` is.
    ///
    /// # Errors
    ///
    /// What the autoloader threw.
    fn unserialize_enum_case(&mut self, _class: &ZStr, _case: &ZStr) -> RtResult<EnumCaseLookup> {
        Ok(EnumCaseLookup::ClassNotFound)
    }

    /// The case object `class::case`.
    ///
    /// # Errors
    ///
    /// When there is no such case.
    fn unserialize_enum(&mut self, class: &ZStr, case: &ZStr) -> RtResult<Value> {
        match self.unserialize_enum_case(class, case)? {
            EnumCaseLookup::Found(v) => Ok(v),
            _ => Err(RuntimeError::Error(format!(
                "Undefined constant {class}::{case}"
            ))),
        }
    }
}

/// A context without a VM: diagnostics are collected, objects are
/// [`PlainObject`]s.
#[derive(Debug)]
pub struct CollectingContext {
    /// The diagnostics reported so far, in order.
    pub diagnostics: Vec<Diagnostic>,
    /// The `precision` setting; `None` is PHP's default, 14.
    pub precision: Option<i64>,
    /// The `serialize_precision` setting; `None` is PHP's default, -1.
    pub serialize_precision: Option<i64>,
}

impl Default for CollectingContext {
    fn default() -> CollectingContext {
        CollectingContext::new()
    }
}

impl CollectingContext {
    /// A context with PHP's default settings.
    #[must_use]
    pub fn new() -> CollectingContext {
        CollectingContext {
            diagnostics: Vec::new(),
            precision: None,
            serialize_precision: None,
        }
    }

    /// Takes the diagnostics collected so far.
    pub fn take(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.diagnostics)
    }

    /// The collected diagnostics as `Level: message` lines.
    #[must_use]
    pub fn messages(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .map(|d| format!("{}: {}", d.level.label(), d.message))
            .collect()
    }
}

impl RuntimeContext for CollectingContext {
    fn diagnostic(&mut self, level: ErrorLevel, message: &str) -> RtResult<()> {
        self.diagnostics.push(Diagnostic {
            level,
            message: message.to_string(),
        });
        Ok(())
    }

    fn precision(&self) -> i64 {
        self.precision.unwrap_or(14)
    }

    fn serialize_precision(&self) -> i64 {
        self.serialize_precision.unwrap_or(-1)
    }
}
