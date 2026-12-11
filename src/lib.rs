use proc_macro::TokenStream;
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Data, DeriveInput, Expr, Fields, Meta, Token, parse_macro_input};

#[proc_macro_derive(Validate, attributes(validate))]
pub fn derive_validate(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let ident = input.ident;

    let Data::Struct(data) = input.data else {
        return syn::Error::new_spanned(ident, "Validate can only be derived for structs")
            .to_compile_error()
            .into();
    };

    let Fields::Named(fields) = data.fields else {
        return syn::Error::new_spanned(ident, "Validate requires named struct fields")
            .to_compile_error()
            .into();
    };

    let mut checks = Vec::new();
    for field in fields.named {
        let Some(field_ident) = field.ident else {
            continue;
        };
        let field_name = field_ident.to_string();
        let mut rules = Vec::new();

        for attr in field
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("validate"))
        {
            let parser = Punctuated::<Meta, Token![,]>::parse_terminated;
            match parser.parse2(
                attr.meta
                    .require_list()
                    .map(|list| list.tokens.clone())
                    .unwrap_or_default(),
            ) {
                Ok(metas) => {
                    for meta in metas {
                        match meta {
                            Meta::Path(path) => {
                                if let Some(segment) = path.segments.last() {
                                    rules.push((segment.ident.to_string(), Vec::<Expr>::new()));
                                }
                            }
                            Meta::List(list) => {
                                let Some(segment) = list.path.segments.last() else {
                                    continue;
                                };
                                let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
                                match parser.parse2(list.tokens) {
                                    Ok(args) => {
                                        rules.push((
                                            segment.ident.to_string(),
                                            args.into_iter().collect::<Vec<_>>(),
                                        ));
                                    }
                                    Err(err) => return err.to_compile_error().into(),
                                }
                            }
                            Meta::NameValue(name_value) => {
                                return syn::Error::new_spanned(
                                    name_value,
                                    "validate rules use Path or List syntax, e.g. IsEmail or MinLength(8)",
                                )
                                .to_compile_error()
                                .into();
                            }
                        }
                    }
                }
                Err(err) => return err.to_compile_error().into(),
            }
        }

        let has_is_optional = rules.iter().any(|(rule, _)| rule == "IsOptional");
        for (rule, args) in rules {
            if rule == "IsOptional" {
                continue;
            }
            checks.push(quote! {
                {
                    let value = ::serde_json::to_value(&self.#field_ident)
                        .unwrap_or(::serde_json::Value::Null);
                    let constraints = ::std::vec![#(::serde_json::json!(#args)),*];
                    if !(#has_is_optional && ::class_validator::is_optional_value(&value))
                        && !::class_validator::validate_rule(#rule, &value, &constraints) {
                        errors.push(::class_validator::FieldValidationError {
                            property: #field_name.to_string(),
                            constraint: #rule.to_string(),
                            message: format!("{} failed {}", #field_name, #rule),
                        });
                    }
                }
            });
        }
    }

    quote! {
        impl ::class_validator::Validate for #ident {
            fn validate(&self) -> ::std::result::Result<(), ::std::vec::Vec<::class_validator::FieldValidationError>> {
                let mut errors = ::std::vec::Vec::new();
                #(#checks)*
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors)
                }
            }
        }
    }
    .into()
}
