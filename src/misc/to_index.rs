pub fn to_index(idx: f64, len: usize) -> usize {
    if idx >= 0.0 {
        let idx = idx as usize;
        assert!(idx < len, "OutOfBoundsError: The index is {idx} but the len is {len}");
        idx
    } else {
        let idx = (-idx) as usize;
        assert!(idx <= len, "OutOfBoundsError: The index is {idx} but the len is {len}");
        len - idx
    }
}
