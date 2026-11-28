use proc_macro2::TokenStream;
use quote::quote_spanned;
use syn::{
    Error, Field, Fields::Named, Ident, ItemStruct, LitStr, Result, parse::Parse, parse_quote,
    parse2, spanned::Spanned,
};

struct NamedField {
    field: Field,
}

impl Parse for NamedField {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        Ok(Self {
            field: Field::parse_named(input)?,
        })
    }
}

pub fn keybind_config(args: &TokenStream, input: TokenStream) -> Result<TokenStream> {
    let mut input: ItemStruct = parse2(input)?;
    if args.is_empty() {
        let id = &input.ident;
        let default_ident = Ident::new("default", input.span());
        let Named(input_fields) = &mut input.fields else {
            return Err(Error::new(
                input.span(),
                "keybinds struct must have named fields",
            ));
        };
        let input_fields = &mut input_fields.named;
        let fields: Vec<_> = input_fields.iter().map(|field|{
            if let Some(ref ident)=field.ident{
                let context = "in map ".to_string()+&ident.to_string();
                let context = LitStr::new(&context, ident.span());
                quote_spanned! {field.span()=>
                                #ident: ::keybinds::__eyre::WrapErr::context(config.parse(::std::stringify!(#ident), strict), #context)?
                }
            }else{
                quote_spanned! {field.span()=> ::std::compile_error!("from config requires a non tuple struct")}
            }
        }).collect();
        let fields_try:Vec<_> = input_fields.iter().map(|field|{
            if let Some(ref ident)=field.ident{
                let context = "in map ".to_string()+&ident.to_string();
                let context = LitStr::new(&context, ident.span());
                quote_spanned! {field.span()=>
                                #ident: (match ::keybinds::__eyre::WrapErr::context(config.try_parse(::std::stringify!(#ident), strict), #context)?{
                                    ::std::option::Option::Some(v) => v,
                                    ::std::option::Option::None => {
                                        ::tracing::warn!("missing map '{}', substituting default map", ::std::stringify!(#ident));
                                        #default_ident.#ident
                                    }
                                })
                }
            }else{
                quote_spanned! {field.span()=> ::std::compile_error!("from config requires a non tuple struct")}
            }
        }).collect();
        let uniqueness: Vec<_> = input_fields.iter().map(assert_uniqueness).collect();
        let help_prefixes: NamedField =
            parse_quote!(help_prefixes: ::std::vec::Vec<::std::string::String>);
        input_fields.push(help_prefixes.field);
        Ok(quote_spanned! {input.span()=>
                           #input
                           impl #id {
                               pub fn from_config(config: ::keybinds::parse_config::Config, strict: bool) -> ::keybinds::__eyre::Result<Self> {
                                   ::std::result::Result::Ok(Self{
                                       #(#fields),*
                                       ,help_prefixes: config.help_prefixes
                                   })
                               }
                               pub fn from_config_with_default(config: ::keybinds::parse_config::Config, strict: bool, #default_ident: Self) -> ::keybinds::__eyre::Result<Self>{
                                   ::std::result::Result::Ok(Self{
                                       #(#fields_try),*
                                       ,help_prefixes: config.help_prefixes
                                   })
                               }
                               #[allow(dead_code)]
                               pub fn assert_uniqueness(){
                                   #(#uniqueness)*
                               }
                           }

        })
    } else {
        Err(Error::new(input.span(), "from_config takes no arguments"))
    }
}

pub fn assert_uniqueness(field: &Field) -> TokenStream {
    let ty = &field.ty;
    quote_spanned! {field.span()=>
        ::keybinds::__macro_support::commands_unique(<<#ty as ::keybinds::__macro_support::BindingMapExt>::T as ::keybinds::Command>::all(), ::std::stringify!(#ty));
    }
}
