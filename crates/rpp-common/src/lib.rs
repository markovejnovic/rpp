pub mod alloc;

/// A piece of source text and what it is.
///
/// Equality compares the text, not where it sits in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaggedStr<'src, Tag> {
    pub str: &'src str,
    pub tag: Tag,
}
