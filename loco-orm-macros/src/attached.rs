//! `#[has_one_attached(avatar)]` and `#[has_many_attached(photos)]` (Rails Active Storage).
//!
//! The macro only writes the accessors and the purge of a destroyed record; the blobs, the
//! attachment rows and the storage service are the application framework's
//! (`loco_rs::attachments`), reached through the path `crate = loco_rs::orm` was given under.

use crate::{quote, Attribute, Error, Ident, Punctuated, Result, Spanned, Token, Tokens};

/// One declared attachment.
pub struct AttachedDecl {
    pub(crate) name: Ident,
    pub(crate) many: bool,
}

/// The names of one `#[has_one_attached(a, b)]` or `#[has_many_attached(a, b)]`.
pub fn parse_attached(attr: &Attribute, many: bool) -> Result<Vec<AttachedDecl>> {
    let names = attr.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)?;
    if names.is_empty() {
        return Err(Error::new(attr.span(), "name the attachment: `(avatar)`"));
    }
    Ok(names
        .into_iter()
        .map(|name| AttachedDecl { name, many })
        .collect())
}

/// The framework's root path: `loco_rs` for `crate = loco_rs::orm`.
pub fn framework_path(krate: Option<&syn::Path>, decl: &AttachedDecl) -> Result<Tokens> {
    let root = krate.and_then(|path| {
        let mut path = path.clone();
        let last = path.segments.pop()?.into_value();
        if last.ident != "orm" || path.segments.is_empty() {
            return None;
        }
        // `pop` leaves the separator in front of the removed segment.
        path.segments.pop_punct();
        Some(quote!(#path))
    });
    root.ok_or_else(|| {
        Error::new(
            decl.name.span(),
            "attachments need the framework's storage: declare the model with \
             `#[model(crate = loco_rs::orm)]`",
        )
    })
}

/// The accessors, `user.avatar()`.
pub fn accessors(model: &Ident, root: &Tokens, decls: &[AttachedDecl]) -> Tokens {
    let methods = decls.iter().map(|decl| {
        let name = &decl.name;
        let text = syn::ext::IdentExt::unraw(name).to_string();
        let handle = if decl.many { quote!(Many) } else { quote!(One) };
        let doc = format!("The `{text}` attachment of this record.");
        quote! {
            #[doc = #doc]
            #[must_use]
            #[inline]
            pub fn #name(&self) -> #root::attachments::#handle<'_, Self> {
                #root::attachments::#handle::__new(self, #text)
            }
        }
    });
    quote! {
        impl #model {
            #(#methods)*
        }
    }
}
