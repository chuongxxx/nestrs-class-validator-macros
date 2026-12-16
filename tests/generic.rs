use class_validator::Validate as ValidateDto;
use nestrs_class_validator_macros::Validate;

#[derive(Validate)]
struct Generic<'a, T, const N: usize>
where
    T: Clone,
{
    #[validate(IsString, MinLength(N))]
    text: &'a str,
    #[validate(IsArray)]
    array: [T; N],
}
#[test]
fn generic_preserves_bounds_lifetime_and_const_parameters() {
    let dto = Generic {
        text: "vv",
        array: [false, true],
    };
    assert!(dto.validate().is_ok());
}
