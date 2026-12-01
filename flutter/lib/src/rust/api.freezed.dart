// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'api.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// dart format off
T _$identity<T>(T value) => value;

/// @nodoc
mixin _$ApiError {
  String get field0;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ApiErrorCopyWith<ApiError> get copyWith =>
      _$ApiErrorCopyWithImpl<ApiError>(this as ApiError, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ApiError &&
            (identical(other.field0, field0) || other.field0 == field0));
  }

  @override
  int get hashCode => Object.hash(runtimeType, field0);

  @override
  String toString() {
    return 'ApiError(field0: $field0)';
  }
}

/// @nodoc
abstract mixin class $ApiErrorCopyWith<$Res> {
  factory $ApiErrorCopyWith(ApiError value, $Res Function(ApiError) _then) =
      _$ApiErrorCopyWithImpl;
  @useResult
  $Res call({String field0});
}

/// @nodoc
class _$ApiErrorCopyWithImpl<$Res> implements $ApiErrorCopyWith<$Res> {
  _$ApiErrorCopyWithImpl(this._self, this._then);

  final ApiError _self;
  final $Res Function(ApiError) _then;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @pragma('vm:prefer-inline')
  @override
  $Res call({
    Object? field0 = null,
  }) {
    return _then(_self.copyWith(
      field0: null == field0
          ? _self.field0
          : field0 // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

/// Adds pattern-matching-related methods to [ApiError].
extension ApiErrorPatterns on ApiError {
  /// A variant of `map` that fallback to returning `orElse`.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case _:
  ///     return orElse();
  /// }
  /// ```

  @optionalTypeArgs
  TResult maybeMap<TResult extends Object?>({
    TResult Function(ApiError_InvalidInput value)? invalidInput,
    TResult Function(ApiError_PermissionDenied value)? permissionDenied,
    TResult Function(ApiError_NotFound value)? notFound,
    TResult Function(ApiError_Internal value)? internal,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput() when invalidInput != null:
        return invalidInput(_that);
      case ApiError_PermissionDenied() when permissionDenied != null:
        return permissionDenied(_that);
      case ApiError_NotFound() when notFound != null:
        return notFound(_that);
      case ApiError_Internal() when internal != null:
        return internal(_that);
      case _:
        return orElse();
    }
  }

  /// A `switch`-like method, using callbacks.
  ///
  /// Callbacks receives the raw object, upcasted.
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case final Subclass2 value:
  ///     return ...;
  /// }
  /// ```

  @optionalTypeArgs
  TResult map<TResult extends Object?>({
    required TResult Function(ApiError_InvalidInput value) invalidInput,
    required TResult Function(ApiError_PermissionDenied value) permissionDenied,
    required TResult Function(ApiError_NotFound value) notFound,
    required TResult Function(ApiError_Internal value) internal,
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput():
        return invalidInput(_that);
      case ApiError_PermissionDenied():
        return permissionDenied(_that);
      case ApiError_NotFound():
        return notFound(_that);
      case ApiError_Internal():
        return internal(_that);
    }
  }

  /// A variant of `map` that fallback to returning `null`.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case final Subclass value:
  ///     return ...;
  ///   case _:
  ///     return null;
  /// }
  /// ```

  @optionalTypeArgs
  TResult? mapOrNull<TResult extends Object?>({
    TResult? Function(ApiError_InvalidInput value)? invalidInput,
    TResult? Function(ApiError_PermissionDenied value)? permissionDenied,
    TResult? Function(ApiError_NotFound value)? notFound,
    TResult? Function(ApiError_Internal value)? internal,
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput() when invalidInput != null:
        return invalidInput(_that);
      case ApiError_PermissionDenied() when permissionDenied != null:
        return permissionDenied(_that);
      case ApiError_NotFound() when notFound != null:
        return notFound(_that);
      case ApiError_Internal() when internal != null:
        return internal(_that);
      case _:
        return null;
    }
  }

  /// A variant of `when` that fallback to an `orElse` callback.
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case _:
  ///     return orElse();
  /// }
  /// ```

  @optionalTypeArgs
  TResult maybeWhen<TResult extends Object?>({
    TResult Function(String field0)? invalidInput,
    TResult Function(String field0)? permissionDenied,
    TResult Function(String field0)? notFound,
    TResult Function(String field0)? internal,
    required TResult orElse(),
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput() when invalidInput != null:
        return invalidInput(_that.field0);
      case ApiError_PermissionDenied() when permissionDenied != null:
        return permissionDenied(_that.field0);
      case ApiError_NotFound() when notFound != null:
        return notFound(_that.field0);
      case ApiError_Internal() when internal != null:
        return internal(_that.field0);
      case _:
        return orElse();
    }
  }

  /// A `switch`-like method, using callbacks.
  ///
  /// As opposed to `map`, this offers destructuring.
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case Subclass2(:final field2):
  ///     return ...;
  /// }
  /// ```

  @optionalTypeArgs
  TResult when<TResult extends Object?>({
    required TResult Function(String field0) invalidInput,
    required TResult Function(String field0) permissionDenied,
    required TResult Function(String field0) notFound,
    required TResult Function(String field0) internal,
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput():
        return invalidInput(_that.field0);
      case ApiError_PermissionDenied():
        return permissionDenied(_that.field0);
      case ApiError_NotFound():
        return notFound(_that.field0);
      case ApiError_Internal():
        return internal(_that.field0);
    }
  }

  /// A variant of `when` that fallback to returning `null`
  ///
  /// It is equivalent to doing:
  /// ```dart
  /// switch (sealedClass) {
  ///   case Subclass(:final field):
  ///     return ...;
  ///   case _:
  ///     return null;
  /// }
  /// ```

  @optionalTypeArgs
  TResult? whenOrNull<TResult extends Object?>({
    TResult? Function(String field0)? invalidInput,
    TResult? Function(String field0)? permissionDenied,
    TResult? Function(String field0)? notFound,
    TResult? Function(String field0)? internal,
  }) {
    final _that = this;
    switch (_that) {
      case ApiError_InvalidInput() when invalidInput != null:
        return invalidInput(_that.field0);
      case ApiError_PermissionDenied() when permissionDenied != null:
        return permissionDenied(_that.field0);
      case ApiError_NotFound() when notFound != null:
        return notFound(_that.field0);
      case ApiError_Internal() when internal != null:
        return internal(_that.field0);
      case _:
        return null;
    }
  }
}

/// @nodoc

class ApiError_InvalidInput extends ApiError {
  const ApiError_InvalidInput(this.field0) : super._();

  @override
  final String field0;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ApiError_InvalidInputCopyWith<ApiError_InvalidInput> get copyWith =>
      _$ApiError_InvalidInputCopyWithImpl<ApiError_InvalidInput>(
          this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ApiError_InvalidInput &&
            (identical(other.field0, field0) || other.field0 == field0));
  }

  @override
  int get hashCode => Object.hash(runtimeType, field0);

  @override
  String toString() {
    return 'ApiError.invalidInput(field0: $field0)';
  }
}

/// @nodoc
abstract mixin class $ApiError_InvalidInputCopyWith<$Res>
    implements $ApiErrorCopyWith<$Res> {
  factory $ApiError_InvalidInputCopyWith(ApiError_InvalidInput value,
          $Res Function(ApiError_InvalidInput) _then) =
      _$ApiError_InvalidInputCopyWithImpl;
  @override
  @useResult
  $Res call({String field0});
}

/// @nodoc
class _$ApiError_InvalidInputCopyWithImpl<$Res>
    implements $ApiError_InvalidInputCopyWith<$Res> {
  _$ApiError_InvalidInputCopyWithImpl(this._self, this._then);

  final ApiError_InvalidInput _self;
  final $Res Function(ApiError_InvalidInput) _then;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? field0 = null,
  }) {
    return _then(ApiError_InvalidInput(
      null == field0
          ? _self.field0
          : field0 // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

/// @nodoc

class ApiError_PermissionDenied extends ApiError {
  const ApiError_PermissionDenied(this.field0) : super._();

  @override
  final String field0;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ApiError_PermissionDeniedCopyWith<ApiError_PermissionDenied> get copyWith =>
      _$ApiError_PermissionDeniedCopyWithImpl<ApiError_PermissionDenied>(
          this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ApiError_PermissionDenied &&
            (identical(other.field0, field0) || other.field0 == field0));
  }

  @override
  int get hashCode => Object.hash(runtimeType, field0);

  @override
  String toString() {
    return 'ApiError.permissionDenied(field0: $field0)';
  }
}

/// @nodoc
abstract mixin class $ApiError_PermissionDeniedCopyWith<$Res>
    implements $ApiErrorCopyWith<$Res> {
  factory $ApiError_PermissionDeniedCopyWith(ApiError_PermissionDenied value,
          $Res Function(ApiError_PermissionDenied) _then) =
      _$ApiError_PermissionDeniedCopyWithImpl;
  @override
  @useResult
  $Res call({String field0});
}

/// @nodoc
class _$ApiError_PermissionDeniedCopyWithImpl<$Res>
    implements $ApiError_PermissionDeniedCopyWith<$Res> {
  _$ApiError_PermissionDeniedCopyWithImpl(this._self, this._then);

  final ApiError_PermissionDenied _self;
  final $Res Function(ApiError_PermissionDenied) _then;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? field0 = null,
  }) {
    return _then(ApiError_PermissionDenied(
      null == field0
          ? _self.field0
          : field0 // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

/// @nodoc

class ApiError_NotFound extends ApiError {
  const ApiError_NotFound(this.field0) : super._();

  @override
  final String field0;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ApiError_NotFoundCopyWith<ApiError_NotFound> get copyWith =>
      _$ApiError_NotFoundCopyWithImpl<ApiError_NotFound>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ApiError_NotFound &&
            (identical(other.field0, field0) || other.field0 == field0));
  }

  @override
  int get hashCode => Object.hash(runtimeType, field0);

  @override
  String toString() {
    return 'ApiError.notFound(field0: $field0)';
  }
}

/// @nodoc
abstract mixin class $ApiError_NotFoundCopyWith<$Res>
    implements $ApiErrorCopyWith<$Res> {
  factory $ApiError_NotFoundCopyWith(
          ApiError_NotFound value, $Res Function(ApiError_NotFound) _then) =
      _$ApiError_NotFoundCopyWithImpl;
  @override
  @useResult
  $Res call({String field0});
}

/// @nodoc
class _$ApiError_NotFoundCopyWithImpl<$Res>
    implements $ApiError_NotFoundCopyWith<$Res> {
  _$ApiError_NotFoundCopyWithImpl(this._self, this._then);

  final ApiError_NotFound _self;
  final $Res Function(ApiError_NotFound) _then;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? field0 = null,
  }) {
    return _then(ApiError_NotFound(
      null == field0
          ? _self.field0
          : field0 // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

/// @nodoc

class ApiError_Internal extends ApiError {
  const ApiError_Internal(this.field0) : super._();

  @override
  final String field0;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @JsonKey(includeFromJson: false, includeToJson: false)
  @pragma('vm:prefer-inline')
  $ApiError_InternalCopyWith<ApiError_Internal> get copyWith =>
      _$ApiError_InternalCopyWithImpl<ApiError_Internal>(this, _$identity);

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        (other.runtimeType == runtimeType &&
            other is ApiError_Internal &&
            (identical(other.field0, field0) || other.field0 == field0));
  }

  @override
  int get hashCode => Object.hash(runtimeType, field0);

  @override
  String toString() {
    return 'ApiError.internal(field0: $field0)';
  }
}

/// @nodoc
abstract mixin class $ApiError_InternalCopyWith<$Res>
    implements $ApiErrorCopyWith<$Res> {
  factory $ApiError_InternalCopyWith(
          ApiError_Internal value, $Res Function(ApiError_Internal) _then) =
      _$ApiError_InternalCopyWithImpl;
  @override
  @useResult
  $Res call({String field0});
}

/// @nodoc
class _$ApiError_InternalCopyWithImpl<$Res>
    implements $ApiError_InternalCopyWith<$Res> {
  _$ApiError_InternalCopyWithImpl(this._self, this._then);

  final ApiError_Internal _self;
  final $Res Function(ApiError_Internal) _then;

  /// Create a copy of ApiError
  /// with the given fields replaced by the non-null parameter values.
  @override
  @pragma('vm:prefer-inline')
  $Res call({
    Object? field0 = null,
  }) {
    return _then(ApiError_Internal(
      null == field0
          ? _self.field0
          : field0 // ignore: cast_nullable_to_non_nullable
              as String,
    ));
  }
}

// dart format on
