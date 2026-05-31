#[cfg(test)]
mod tests {
    use dynamic_proxy::{
        dynamic_proxy, AsyncDynamicProxy, DynamicProxy, InvocationError, InvocationInfo, RpcEncoder,
    };
    use std::any::TypeId;

    pub struct Interceptor;

    pub struct GenericInterceptor;

    pub struct MissingReturnInterceptor;

    pub struct WrongReturnInterceptor;

    pub struct NonCloneResult {
        value: i32,
    }

    pub struct StringEncoder;

    impl DynamicProxy for Interceptor {
        fn call(&self, invocation: &mut InvocationInfo) {
            let a = invocation.get_arg_value::<i32>(0);
            let b = invocation.get_arg_value::<i32>(1);
            assert_eq!(invocation.get_arg_value_by_name::<i32>("a"), a);
            assert_eq!(invocation.get_arg_value_by_name::<i32>("b"), b);
            assert_eq!(invocation.arg_names[0], "a");
            assert_eq!(invocation.arg_names[1], "b");
            assert_eq!(invocation.get_arg_type(1), TypeId::of::<i32>());
            let expected_return_type = match invocation.func_name {
                "notify" => TypeId::of::<()>(),
                "non_clone" => TypeId::of::<NonCloneResult>(),
                "add_ref" => TypeId::of::<i32>(),
                "add_mut" => TypeId::of::<i32>(),
                _ => TypeId::of::<i32>(),
            };
            assert_eq!(invocation.return_type, expected_return_type);
            match invocation.func_name {
                "non_clone" => invocation.set_return_value(NonCloneResult { value: a + b }),
                _ => invocation.set_return_value(match invocation.func_name {
                    "add" => a + b,
                    "add_ref" => a + b,
                    "add_mut" => a + b,
                    "subtract" => a - b,
                    _ => 0,
                }),
            }
        }
    }

    impl AsyncDynamicProxy for Interceptor {
        async fn call_async(&self, invocation: &mut InvocationInfo<'_>) {
            let a = invocation.get_arg_value::<i32>(0);
            let b = invocation.get_arg_value::<i32>(1);
            assert_eq!(invocation.arg_names[0], "a");
            assert_eq!(invocation.arg_names[1], "b");
            assert_eq!(invocation.get_arg_type(1), TypeId::of::<i32>());
            let expected_return_type = match invocation.func_name {
                "notify_async" => TypeId::of::<()>(),
                "non_clone_async" => TypeId::of::<NonCloneResult>(),
                _ => TypeId::of::<i32>(),
            };
            assert_eq!(invocation.return_type, expected_return_type);
            match invocation.func_name {
                "non_clone_async" => invocation.set_return_value(NonCloneResult { value: a + b }),
                _ => invocation.set_return_value(match invocation.func_name {
                    "add" => a + b,
                    "subtract" => a - b,
                    "add_async" => a + b,
                    _ => 0,
                }),
            }
        }
    }

    impl DynamicProxy for GenericInterceptor {
        fn call(&self, invocation: &mut InvocationInfo) {
            assert_eq!(invocation.func_name, "identity");
            assert_eq!(invocation.arg_names[0], "value");
            assert_eq!(invocation.return_type, TypeId::of::<String>());
            invocation.set_return_value(invocation.get_arg_value::<String>(0).clone());
        }
    }

    impl DynamicProxy for MissingReturnInterceptor {
        fn call(&self, _invocation: &mut InvocationInfo) {}
    }

    impl DynamicProxy for WrongReturnInterceptor {
        fn call(&self, invocation: &mut InvocationInfo) {
            invocation.set_return_value(String::from("wrong"));
        }
    }

    impl RpcEncoder for StringEncoder {
        type EncodedValue = String;
        type Error = String;

        fn encode_arg(
            &self,
            name: &str,
            value: &(dyn std::any::Any + Send + Sync),
        ) -> Result<Self::EncodedValue, Self::Error> {
            if let Some(value) = value.downcast_ref::<String>() {
                return Ok(format!("{name}={value}"));
            }
            if let Some(value) = value.downcast_ref::<i32>() {
                return Ok(format!("{name}={value}"));
            }
            Err(format!("unsupported argument `{name}`"))
        }
    }

    #[dynamic_proxy(Interceptor)]
    pub trait MyTrait {
        fn add(self, a: i32, b: i32) -> i32;
        fn subtract(self, a: i32, b: i32) -> i32;
        fn add_ref(&self, a: i32, b: i32) -> i32;
        fn add_mut(&mut self, a: i32, b: i32) -> i32;
        fn notify(self, a: i32, b: i32);
        fn non_clone(self, a: i32, b: i32) -> NonCloneResult;
        async fn add_async(self, a: i32, b: i32) -> i32;
        async fn notify_async(self, a: i32, b: i32);
        async fn non_clone_async(self, a: i32, b: i32) -> NonCloneResult;
    }

    #[dynamic_proxy(GenericInterceptor)]
    pub trait GenericTrait<T: 'static + Send + Sync> {
        fn identity(self, value: T) -> T;
    }

    #[dynamic_proxy(MissingReturnInterceptor)]
    pub trait MissingReturnTrait {
        fn missing(self) -> i32;
    }

    #[dynamic_proxy(WrongReturnInterceptor)]
    pub trait WrongReturnTrait {
        fn wrong(self) -> i32;
    }

    #[test]
    fn add() {
        use crate::tests::Interceptor;
        // use crate::tests::MyTrait;
        let s = Interceptor {};
        assert_eq!(s.add(6, 7), 13);
    }

    #[test]
    fn subtract() {
        use crate::tests::Interceptor;
        // use crate::tests::MyTrait;
        let s = Interceptor {};
        assert_eq!(s.subtract(8, 3), 5);
    }

    #[test]
    fn add_ref() {
        use crate::tests::Interceptor;
        let s = Interceptor {};
        assert_eq!(s.add_ref(6, 7), 13);
    }

    #[test]
    fn add_mut() {
        use crate::tests::Interceptor;
        let mut s = Interceptor {};
        assert_eq!(s.add_mut(6, 7), 13);
    }

    #[tokio::test]
    async fn add_async() {
        use crate::tests::Interceptor;
        // use crate::tests::MyTrait;
        let s = Interceptor {};
        assert_eq!(s.add_async(6, 7).await, 13);
    }

    #[test]
    fn notify() {
        use crate::tests::Interceptor;
        let s = Interceptor {};
        s.notify(1, 2);
    }

    #[tokio::test]
    async fn notify_async() {
        use crate::tests::Interceptor;
        let s = Interceptor {};
        s.notify_async(1, 2).await;
    }

    #[test]
    fn non_clone() {
        use crate::tests::Interceptor;
        let s = Interceptor {};
        assert_eq!(s.non_clone(6, 7).value, 13);
    }

    #[tokio::test]
    async fn non_clone_async() {
        use crate::tests::Interceptor;
        let s = Interceptor {};
        assert_eq!(s.non_clone_async(6, 7).await.value, 13);
    }

    #[test]
    fn generic_trait() {
        use crate::tests::GenericInterceptor;
        let s = GenericInterceptor {};
        assert_eq!(s.identity(String::from("hello")), "hello");
    }

    #[test]
    fn checked_helpers_report_errors() {
        let mut invocation = InvocationInfo {
            func_name: "manual",
            arg_names: &["name"],
            arg_values: &[Box::new(String::from("kamyar"))],
            return_type: TypeId::of::<i32>(),
            return_value: None,
        };

        assert_eq!(invocation.try_get_arg_value::<String>(0).unwrap(), "kamyar");
        assert_eq!(
            invocation
                .try_get_arg_value_by_name::<String>("missing")
                .unwrap_err(),
            InvocationError::ArgumentNameNotFound {
                name: "missing".to_string(),
            }
        );
        assert_eq!(
            invocation.try_get_arg_type(2).unwrap_err(),
            InvocationError::ArgumentIndexOutOfBounds { index: 2, len: 1 }
        );

        assert_eq!(
            invocation.try_take_return_value::<i32>().unwrap_err(),
            InvocationError::ReturnValueMissing {
                func_name: "manual".to_string(),
                expected: "i32",
            }
        );
    }

    #[test]
    fn rpc_encoder_encodes_type_erased_args() {
        let encoder = StringEncoder;
        let value: Box<dyn std::any::Any + Send + Sync> = Box::new(String::from("abc"));
        assert_eq!(encoder.encode_arg("id", value.as_ref()).unwrap(), "id=abc");
    }

    #[test]
    #[should_panic(expected = "dynamic_proxy: `missing` did not set a return value of type `i32`")]
    fn missing_return_value_has_clear_panic() {
        use crate::tests::MissingReturnInterceptor;
        let s = MissingReturnInterceptor {};
        let _ = s.missing();
    }

    #[test]
    #[should_panic(
        expected = "dynamic_proxy: `wrong` returned a value with the wrong type; expected `i32`"
    )]
    fn wrong_return_value_has_clear_panic() {
        use crate::tests::WrongReturnInterceptor;
        let s = WrongReturnInterceptor {};
        let _ = s.wrong();
    }
}
