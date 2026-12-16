use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    Data, DeriveInput, Expr, Fields, GenericArgument, Generics, Meta, PathArguments, Token, Type,
    parse_macro_input, parse_quote,
};

#[proc_macro_derive(Validate, attributes(validate))]
pub fn derive_validate(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> syn::Result<Tokens> {
    const OPTIONAL: &str = "IsOptional";
    const NESTED: &str = "ValidateNested";
    let ident = input.ident;
    let mut generics = input.generics;
    let Data::Struct(data) = input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "Validate can only be derived for structs",
        ));
    };
    let Fields::Named(fields) = data.fields else {
        return Err(syn::Error::new_spanned(
            ident,
            "Validate requires named struct fields",
        ));
    };

    let mut checks = Vec::new();
    for field in fields.named {
        let Some(field_ident) = field.ident else {
            continue;
        };
        let field_name = field_ident.to_string();
        let field_name = field_name.strip_prefix("r#").unwrap_or(&field_name);
        let ty = &field.ty;
        let mut rules = Vec::new();
        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("validate"))
        {
            let list = attr.meta.require_list()?;
            let metas =
                Punctuated::<Meta, Token![,]>::parse_terminated.parse2(list.tokens.clone())?;
            if metas.is_empty() {
                return Err(syn::Error::new_spanned(
                    list,
                    "validate requires at least one rule",
                ));
            }
            for meta in metas {
                let name = meta
                    .path()
                    .segments
                    .last()
                    .expect("nonempty path")
                    .ident
                    .clone();
                let args = match &meta {
                    Meta::Path(_) => Vec::new(),
                    Meta::List(list) => Punctuated::<Expr, Token![,]>::parse_terminated
                        .parse2(list.tokens.clone())?
                        .into_iter()
                        .collect(),
                    Meta::NameValue(_) => {
                        return Err(syn::Error::new_spanned(
                            meta,
                            "validate rules use Path or List syntax, e.g. IsEmail or MinLength(8)",
                        ));
                    }
                };
                let rule = name.to_string();
                if matches!(rule.as_str(), OPTIONAL | "isOptional" | NESTED) && !args.is_empty() {
                    return Err(syn::Error::new_spanned(
                        name,
                        "this validation marker does not take arguments",
                    ));
                }
                rules.push((rule, args));
            }
        }

        let optional = rules
            .iter()
            .any(|(name, _)| matches!(name.as_str(), OPTIONAL | "isOptional"));
        if rules.iter().any(|(name, _)| name == NESTED) {
            checks.push(nested(
                ty,
                quote!(&self.#field_ident),
                quote!(#field_name),
                &mut generics,
            ));
        }

        let rules: Vec<_> = rules
            .into_iter()
            .filter(|(name, _)| !matches!(name.as_str(), OPTIONAL | "isOptional" | NESTED))
            .collect();
        if rules.is_empty() {
            continue;
        }
        generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(#ty: ::class_validator::Serialize));

        let simple = rules.into_iter().map(|(rule, args)| {
            quote! {
                {
                    let constraints = (|| -> ::std::result::Result<
                        ::std::vec::Vec<::serde_json::Value>, ::serde_json::Error
                    > {
                        Ok(::std::vec![#(::serde_json::to_value(&(#args))?),*])
                    })();
                    if !constraints.is_ok_and(|constraints|
                        ::class_validator::validate_rule(#rule, &value, &constraints)
                    ) {
                        errors.push(::class_validator::FieldValidationError {
                            property: #field_name.to_owned(),
                            constraint: #rule.to_owned(),
                            message: ::std::format!("{} failed {}", #field_name, #rule),
                        });
                    }
                }
            }
        });
        checks.push(quote! {
            match ::serde_json::to_value(&self.#field_ident) {
                Ok(value) if !(#optional && ::class_validator::is_optional_value(&value)) => {
                    #(#simple)*
                }
                Ok(_) => {}
                Err(_) => errors.push(::class_validator::FieldValidationError {
                    property: #field_name.to_owned(),
                    constraint: "Serialization".to_owned(),
                    message: ::std::format!("{} could not be serialized for validation", #field_name),
                }),
            }
        });
    }

    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics ::class_validator::Validate for #ident #type_generics #where_clause {
            fn validate(&self) -> ::std::result::Result<(), ::std::vec::Vec<::class_validator::FieldValidationError>> {
                let mut errors = ::std::vec::Vec::new();
                #(#checks)*
                if errors.is_empty() { Ok(()) } else { Err(errors) }
            }
        }
    })
}

fn nested(ty: &Type, field: Tokens, path: Tokens, generics: &mut Generics) -> Tokens {
    match ty {
        Type::Reference(reference) => {
            return nested(&reference.elem, quote!(*#field), path, generics);
        }
        Type::Array(array) => return nested_items(&array.elem, field, path, generics),
        Type::Slice(slice) => return nested_items(&slice.elem, field, path, generics),
        Type::Path(ty) if ty.qself.is_none() => {
            if let Some(last) = ty.path.segments.last()
                && let PathArguments::AngleBracketed(args) = &last.arguments
                && let Some(GenericArgument::Type(inner)) = args.args.first()
            {
                match last.ident.to_string().as_str() {
                    "Option" => {
                        let walk = nested(inner, quote!(child), path, generics);
                        return quote! { if let Some(child) = (#field).as_ref() { #walk } };
                    }
                    "Vec" => return nested_items(inner, field, path, generics),
                    "Box" => return nested(inner, quote!(&**(#field)), path, generics),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    generics
        .make_where_clause()
        .predicates
        .push(parse_quote!(#ty: ::class_validator::Validate));
    quote! {
        if let Err(child_errors) = ::class_validator::Validate::validate(#field) {
            for mut child_error in child_errors {
                child_error.property = ::std::format!("{}.{}", #path, child_error.property);
                errors.push(child_error);
            }
        }
    }
}

fn nested_items(ty: &Type, field: Tokens, path: Tokens, generics: &mut Generics) -> Tokens {
    let walk = nested(ty, quote!(child), quote!(child_path), generics);
    quote! {
        for (index, child) in (#field).iter().enumerate() {
            let child_path = ::std::format!("{}.{}", #path, index);
            #walk
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_attribute_forms() {
        for input in [
            parse_quote!(
                struct Dto {
                    #[validate]
                    field: String,
                }
            ),
            parse_quote!(
                struct Dto {
                    #[validate()]
                    field: String,
                }
            ),
            parse_quote!(
                struct Dto {
                    #[validate(IsOptional(false))]
                    field: String,
                }
            ),
            parse_quote!(
                struct Dto {
                    #[validate(ValidateNested(true))]
                    field: String,
                }
            ),
        ] {
            assert!(expand(input).is_err());
        }
    }
}
