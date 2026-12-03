/// Grow a resizable VMO only after both vector reservations succeed.
/// Frame commit runs last so a failed `try_reserve` cannot leak page frames
/// or leave `pfns.len()` ahead of `page_count`.
pub fn vmo_reserve_grow<E>(
    additional_pages: usize,
    extra_bytes: usize,
    reserve_pfns: impl FnOnce(usize) -> Result<(), E>,
    reserve_data: impl FnOnce(usize) -> Result<(), E>,
) -> Result<(), E> {
    reserve_pfns(additional_pages)?;
    reserve_data(extra_bytes)?;
    Ok(())
}

/// Push `additional` frames after capacity is reserved. On allocator failure,
/// pop and free the frames from this grow so `pfns.len()` matches the previous
/// `page_count`.
pub fn vmo_push_grown_frames<E>(
    pfns: &mut Vec<Option<u64>>,
    additional: usize,
    mut alloc: impl FnMut() -> Option<u64>,
    mut free: impl FnMut(u64),
    no_memory: E,
) -> Result<(), E> {
    let start = pfns.len();
    for _ in 0..additional {
        match alloc() {
            Some(frame) => pfns.push(Some(frame)),
            None => {
                for pfn in pfns.drain(start..).flatten() {
                    free(pfn);
                }
                return Err(no_memory);
            }
        }
    }
    Ok(())
}
