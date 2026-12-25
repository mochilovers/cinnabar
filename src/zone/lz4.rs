fn length(data: &[u8], at: &mut usize, mut n: usize) -> Result<usize, String>
{
    if n == 15
    {
        loop
        {
            let byte = *data.get(*at).ok_or("lz4 length running past the block")?;
            *at += 1;
            n += usize::from(byte);
            if byte != 255
            {
                break;
            }
        }
    }
    Ok(n)
}

pub(crate) fn block(data: &[u8], size: usize) -> Result<Vec<u8>, String>
{
    let mut out = Vec::with_capacity(size);
    let mut at = 0;
    loop
    {
        let token = *data.get(at).ok_or("lz4 block ending before its last literals")?;
        at += 1;
        let literals = length(data, &mut at, usize::from(token >> 4))?;
        let end = at
            .checked_add(literals)
            .filter(|end| *end <= data.len())
            .ok_or("lz4 literals run past the block")?;
        if out.len() + literals > size
        {
            return Err("lz4 block making more than its header says".into());
        }
        out.extend_from_slice(&data[at..end]);
        at = end;
        if at == data.len()
        {
            break;
        }
        let back = data
            .get(at..at + 2)
            .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or("lz4 match with no distance")?;
        at += 2;
        if back == 0 || back > out.len()
        {
            return Err("lz4 match reaching back before the block began".into());
        }
        let matched = length(data, &mut at, usize::from(token & 15))? + 4;
        if out.len() + matched > size
        {
            return Err("lz4 block making more than its header says".into());
        }
        let from = out.len() - back;
        for n in 0..matched
        {
            out.push(out[from + n]);
        }
    }
    match out.len() == size
    {
        true => Ok(out),
        false => Err(format!("lz4 block made {} bytes where its header says {size}", out.len())),
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn literals_and_overlapping_matches_come_out_whole()
    {
        let mut packed = vec![0x35, b'a', b'b', b'c', 3, 0];
        packed.push(0xff);
        packed.push(5);
        packed.extend_from_slice(b"0123456789ABCDEFGHIJ");
        packed.extend_from_slice(&[1, 0, 3]);
        packed.extend_from_slice(&[0x20, b'y', b'z']);
        let mut want = b"abcabcabcabc".to_vec();
        want.extend_from_slice(b"0123456789ABCDEFGHIJ");
        want.extend(std::iter::repeat_n(b'J', 22));
        want.extend_from_slice(b"yz");
        assert_eq!(block(&packed, want.len()).unwrap(), want);
        assert!(block(&packed, want.len() + 1).is_err() && block(&packed, want.len() - 1).is_err());
    }

    #[test]
    fn broken_blocks_are_refused_and_never_panic()
    {
        assert!(block(&[0x10, b'a', 5, 0], 10).unwrap_err().contains("before"));
        assert!(block(&[0x50, b'a'], 5).unwrap_err().contains("past"));
        assert!(block(&[], 0).is_err());
        let packed = [0x35, b'a', b'b', b'c', 3, 0, 0xff, 5];
        for cut in 0..packed.len()
        {
            let _ = block(&packed[..cut], 64);
        }
        let noise: Vec<u8> = (0..2048u32).map(|n| (n.wrapping_mul(2654435761) >> 9) as u8).collect();
        let _ = block(&noise, 1 << 16);
    }
}
