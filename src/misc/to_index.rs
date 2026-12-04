/// For single-element access (`s[i]`): positive index must be strictly less than `len`.
pub fn to_index(idx: f64, len: usize) -> usize {
    if idx >= 0.0 {
        let idx = idx as usize;
        assert!(idx < len, "OutOfBoundsError: The index is {idx} but the len is {len}");
        idx
    } else {
        let neg = (-idx) as usize;
        assert!(neg <= len, "OutOfBoundsError: The index is {idx} but the len is {len}");
        len - neg
    }
}

/// For slice bounds (`start..end` / `start..=end`): allows `len` as an upper bound.
pub fn to_bound_index(idx: f64, len: usize) -> usize {
    if idx >= 0.0 {
        let bound = idx as usize;
        assert!(bound <= len, "OutOfBoundsError: The bound is {bound} but the len is {len}");
        bound
    } else {
        let neg = (-idx) as usize;
        assert!(neg <= len, "OutOfBoundsError: The bound is {neg} but the len is {len}");
        len - neg
    }
}
