use std::{
    alloc::{AllocError, Allocator, Layout},
    cell::Cell,
    fmt,
    mem::MaybeUninit,
    ptr::NonNull,
};

pub struct StackFallback<const N: usize, F: Allocator> {
    buf: [Cell<MaybeUninit<u8>>; N],
    used: Cell<usize>,
    fallback: F,
}

impl<const N: usize, F: Allocator> StackFallback<N, F> {
    pub const fn new(alloc: F) -> Self {
        Self {
            buf: [const { Cell::new(MaybeUninit::uninit()) }; N],
            used: Cell::new(0),
            fallback: alloc,
        }
    }

    fn alloc_stack(&self, layout: Layout) -> Option<NonNull<[u8]>> {
        let used = self.used.get();

        let addr = self.buf.as_ptr().addr() + used;
        let padding = addr.checked_next_multiple_of(layout.align())? - addr;

        let start = used.checked_add(padding)?;
        let end = start.checked_add(layout.size())?;
        let block = self.block(start, end)?;

        self.used.set(end);
        Some(block)
    }

    fn resize_in_place(
        &self,
        start: usize,
        old: Layout,
        new: Layout,
    ) -> Option<NonNull<[u8]>> {
        let is_last = self.is_last(start, old);
        if !is_last && new.size() > old.size() {
            return None;
        }

        let end = start.checked_add(new.size())?;
        let block = self.block(start, end)?;
        if !block.cast::<u8>().addr().get().is_multiple_of(new.align()) {
            return None;
        }

        if is_last {
            self.used.set(end);
        }
        Some(block)
    }

    fn block(&self, start: usize, end: usize) -> Option<NonNull<[u8]>> {
        let cells = NonNull::from(self.buf.get(start..end)?);
        Some(NonNull::slice_from_raw_parts(cells.cast(), cells.len()))
    }

    fn offset_of(&self, ptr: NonNull<u8>) -> Option<usize> {
        let offset = ptr.addr().get().checked_sub(self.buf.as_ptr().addr())?;
        (offset < self.buf.len()).then_some(offset)
    }

    const fn is_last(&self, start: usize, layout: Layout) -> bool {
        start + layout.size() == self.used.get()
    }

    #[expect(unsafe_code, reason = "copies between raw blocks")]
    unsafe fn resize_stack(
        &self,
        ptr: NonNull<u8>,
        start: usize,
        old: Layout,
        new: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        if let Some(block) = self.resize_in_place(start, old, new) {
            return Ok(block);
        }

        let block = self.allocate(new)?;
        let len = old.size().min(new.size());

        unsafe {
            ptr.copy_to_nonoverlapping(block.cast(), len);
        }
        unsafe {
            self.deallocate(ptr, old);
        }

        Ok(block)
    }
}

impl<const N: usize, F: Allocator + fmt::Debug> fmt::Debug
    for StackFallback<N, F>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StackFallback")
            .field("capacity", &self.buf.len())
            .field("used", &self.used.get())
            .field("fallback", &self.fallback)
            .finish()
    }
}

#[expect(unsafe_code, reason = "implements `Allocator`")]
unsafe impl<const N: usize, F: Allocator> Allocator for &StackFallback<N, F> {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.size() == 0 {
            return Ok(empty(layout));
        }

        self.alloc_stack(layout)
            .map_or_else(|| self.fallback.allocate(layout), Ok)
    }

    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        if layout.size() == 0 {
            return;
        }

        let Some(start) = self.offset_of(ptr) else {
            return unsafe { self.fallback.deallocate(ptr, layout) };
        };

        if self.is_last(start, layout) {
            self.used.set(start);
        }
    }

    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        if old_layout.size() == 0 {
            return self.allocate(new_layout);
        }

        let Some(start) = self.offset_of(ptr) else {
            return unsafe { self.fallback.grow(ptr, old_layout, new_layout) };
        };

        unsafe { self.resize_stack(ptr, start, old_layout, new_layout) }
    }

    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old_layout: Layout,
        new_layout: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        if new_layout.size() == 0 {
            unsafe {
                self.deallocate(ptr, old_layout);
            }
            return Ok(empty(new_layout));
        }

        let Some(start) = self.offset_of(ptr) else {
            return unsafe {
                self.fallback.shrink(ptr, old_layout, new_layout)
            };
        };

        unsafe { self.resize_stack(ptr, start, old_layout, new_layout) }
    }
}

const fn empty(layout: Layout) -> NonNull<[u8]> {
    NonNull::slice_from_raw_parts(layout.dangling_ptr(), 0)
}
