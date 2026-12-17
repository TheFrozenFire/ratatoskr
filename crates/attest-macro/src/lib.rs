//! Attribute macro for `attest::defi_proofs`.

use proc_macro::TokenStream;
use proc_macro2::Ident;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{bracketed, parse_macro_input, ItemFn, LitStr, Token};

struct ProofAttr {
    path: LitStr,
    theories: Vec<LitStr>,
    relation: LitStr,
}

impl Parse for ProofAttr {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut path: Option<LitStr> = None;
        let mut theories: Option<Vec<LitStr>> = None;
        let mut relation: Option<LitStr> = None;
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "path" {
                path = Some(input.parse()?);
            } else if key == "theory" {
                theories = Some(parse_theories(input)?);
            } else if key == "relation" {
                relation = Some(input.parse()?);
            } else {
                return Err(syn::Error::new(
                    key.span(),
                    "expected `path`, `theory`, or `relation`",
                ));
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        let path = path.ok_or_else(|| input.error("missing `path`"))?;
        let theories = theories.ok_or_else(|| input.error("missing `theory`"))?;
        let relation = relation.ok_or_else(|| input.error("missing `relation`"))?;
        if path.value().is_empty() {
            return Err(syn::Error::new(path.span(), "`path` is empty"));
        }
        if theories.is_empty() {
            return Err(syn::Error::new(path.span(), "`theory` is empty"));
        }
        match relation.value().as_str() {
            "cleared" | "floor" | "ceil" => {}
            _ => {
                return Err(syn::Error::new(
                    relation.span(),
                    "`relation` is `cleared`, `floor`, or `ceil`",
                ));
            }
        }
        Ok(ProofAttr {
            path,
            theories,
            relation,
        })
    }
}

fn parse_theories(input: ParseStream) -> syn::Result<Vec<LitStr>> {
    if input.peek(syn::token::Bracket) {
        let content;
        bracketed!(content in input);
        let list = Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?;
        Ok(list.into_iter().collect())
    } else {
        Ok(vec![input.parse()?])
    }
}

fn is_defi_proofs(attr: &syn::Attribute) -> bool {
    attr.path()
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "defi_proofs")
}

/// Record one or more `defi-proofs` statements on a test.
///
/// ```ignore
/// #[defi_proofs(
///     path = "rocq/curve/ConstantProduct.v",
///     theory = ["cp_monotone", "cp_bounded"],
///     relation = "floor",
/// )]
/// ```
///
/// `relation` is `cleared` for the proved statement, `floor` for the
/// integer floor of that statement, or `ceil` for the integer ceiling.
/// A second attribute on the same function adds another record.
#[proc_macro_attribute]
pub fn defi_proofs(attr: TokenStream, item: TokenStream) -> TokenStream {
    let current = parse_macro_input!(attr as ProofAttr);
    let mut func = parse_macro_input!(item as ItemFn);
    let mut proofs = vec![current];
    let mut kept = Vec::new();
    for attr in func.attrs.drain(..) {
        if is_defi_proofs(&attr) {
            match attr.parse_args::<ProofAttr>() {
                Ok(proof) => proofs.push(proof),
                Err(error) => return error.into_compile_error().into(),
            }
        } else {
            kept.push(attr);
        }
    }
    func.attrs = kept;

    let name = &func.sig.ident;
    let mut statics = Vec::new();
    for (index, proof) in proofs.iter().enumerate() {
        let ProofAttr {
            path,
            theories,
            relation,
        } = proof;
        for (theory_index, theory) in theories.iter().enumerate() {
            let static_name = Ident::new(&format!("__ATTEST_{index}_{theory_index}"), name.span());
            statics.push(quote! {
                #[::attest::distributed_slice(::attest::ATTESTATIONS)]
                #[linkme(crate = ::attest::linkme)]
                static #static_name: ::attest::Attestation = ::attest::Attestation {
                    module_path: module_path!(),
                    test: stringify!(#name),
                    path: #path,
                    theory: #theory,
                    relation: #relation,
                };
            });
        }
    }
    func.block
        .stmts
        .insert(0, syn::parse_quote!({ #(#statics)* }));
    quote!(#func).into()
}
