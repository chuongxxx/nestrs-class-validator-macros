use class_validator::Validate as ValidateDto;
use nestrs_class_validator_macros::Validate;
use serde::{Serialize, Serializer};

#[derive(Validate)]
struct ActualDto {
    #[validate(IsEmail)]
    email: String,
    #[validate(isOptional, MinLength(2))]
    locale: Option<String>,
    #[validate(MinLength(2), MaxLength(5))]
    label: String,
    #[validate(IsArray)]
    ids: Vec<String>,
}

#[test]
fn passes_rule_arguments_to_published_runtime_and_skips_nullable_fields() {
    let mut dto = ActualDto {
        email: "tester@example.test".into(),
        locale: None,
        label: "good".into(),
        ids: vec![],
    };
    assert!(dto.validate().is_ok());
    dto.locale = Some("".into());
    dto.label = "too long".into();
    let errors = dto.validate().unwrap_err();
    assert_eq!(
        errors
            .iter()
            .map(|e| (e.property.as_str(), e.constraint.as_str()))
            .collect::<Vec<_>>(),
        [("locale", "MinLength"), ("label", "MaxLength")]
    );
}

#[derive(Validate)]
struct Child {
    #[validate(MinLength(1))]
    label: String,
}

#[derive(Validate)]
struct Parent<T> {
    #[validate(ValidateNested)]
    child: T,
    #[validate(IsOptional, ValidateNested)]
    children: Option<Vec<Box<T>>>,
    #[validate(ValidateNested)]
    array: [T; 1],
}

#[test]
fn validates_generic_children_without_json_serialization_and_preserves_paths() {
    let parent = Parent {
        child: Child { label: "".into() },
        children: Some(vec![
            Box::new(Child {
                label: "good".into(),
            }),
            Box::new(Child { label: "".into() }),
        ]),
        array: [Child { label: "".into() }],
    };
    let errors = parent.validate().unwrap_err();
    assert_eq!(
        errors
            .iter()
            .map(|e| e.property.as_str())
            .collect::<Vec<_>>(),
        ["child.label", "children.1.label", "array.0.label"]
    );
}

struct Failing;
impl Serialize for Failing {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("expected fixture failure"))
    }
}

#[derive(Validate)]
struct Broken {
    #[validate(IsOptional, IsString)]
    field: Option<Failing>,
}

#[test]
fn serializer_error_is_not_optional_null() {
    assert!(Broken { field: None }.validate().is_ok());
    let errors = Broken {
        field: Some(Failing),
    }
    .validate()
    .unwrap_err();
    assert_eq!(errors[0].property, "field");
    assert_eq!(errors[0].constraint, "Serialization");
}
