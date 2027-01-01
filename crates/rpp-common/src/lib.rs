pub mod alloc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaggedStringView<Tag> {
    // TODO(markovejnovic): should just use &str
    pub start: usize,
    pub len: usize,
    pub tag: Tag,
}

#[derive(Debug)]
pub struct MutEndView<'a, Tag> {
    str: &'a mut TaggedStringView<Tag>,
}

impl<'a, Tag> MutEndView<'a, Tag> {
    pub fn set(&mut self, value: usize) {
        self.str.len = value - self.str.start;
    }
}

impl<Tag> TaggedStringView<Tag> {
    pub const fn end(&self) -> usize {
        self.start + self.len
    }

    pub const fn end_mut<'a>(&'a mut self) -> MutEndView<'a, Tag> {
        // i wish we could overload assignment.
        MutEndView { str: self }
    }
}
