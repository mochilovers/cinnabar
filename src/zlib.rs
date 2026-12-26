use miniz_oxide::inflate::{DecompressError, TINFLStatus, decompress_to_vec_with_limit, decompress_to_vec_zlib_with_limit};

fn said(fault: DecompressError, most: usize) -> String {
    match fault.status {
        TINFLStatus::FailedCannotMakeProgress | TINFLStatus::NeedsMoreInput => "deflate stream ends before it says it does".into(),
        TINFLStatus::HasMoreOutput => format!("deflate stream making more than the {most} bytes it may"),
        TINFLStatus::Adler32Mismatch => "zlib stream whose check does not match what it makes".into(),
        _ => "not a deflate stream, or a damaged one".into(),
    }
}

pub(crate) fn deflate(data: &[u8], most: usize) -> Result<Vec<u8>, String> {
    decompress_to_vec_with_limit(data, most).map_err(|fault| said(fault, most))
}

pub(crate) fn zlib(data: &[u8], most: usize) -> Result<Vec<u8>, String> {
    decompress_to_vec_zlib_with_limit(data, most).map_err(|fault| said(fault, most))
}

pub(crate) fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    deflate_stored(&mut out, data);

    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }

    out.extend_from_slice(&((b << 16) | a).to_be_bytes());

    out
}

pub(crate) fn deflate_stored(out: &mut Vec<u8>, data: &[u8]) {
    let mut chunks = data.chunks(0xFFFF).peekable();
    if chunks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }

    while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        out.push(last as u8);
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZLIB_DYNAMIC: &str = "78da6dd44d4a04311040e1bda7981348ea3f413ccb6c9c5da3a0e8f94d7023c5db3e1a52f591cef5f8795ccf9f1fdfef6f5ff7717bbd8d97a7eb7f93ddaa35dd4d5ab3dd666bbe9bb616bbadd672376badce197d98b9a3b7b6ce877d1a39ab448f6717e903c9d9267b34a270b090000c49d090020e99e0210b407490880a90a892891a98a89389069868828916dd8f0926bac0c406989880892998989189399858908925985891894d30b105263ec0c4054c5ce9af31307107130f30f124132f30f14926bec024069984804928988481493898448049243d25052631c1241699e40093143249059334324907930c30c904932c30c90926b9c0a4069894d003ab64520626e564520126956452052635c1a4d69fc92ffe8612f8";
    const DEFLATE_FIXED: &str = "cb492d4bcdd12bca2fcd4b298e3750b05530b0e6ca411633048a99a3891901c50cd1c48c816216686226403123343153a098259a981950cc184dcc1c6407ba632c8082266862962085e8ae310479c5145d10e41743740719827c63862e688c2d284cb08485a12996c03034c3121a86e65882c3d0024b78185a62091023036c2162648825488c8cb08589913196303132c1162646a658c2c4c80c4b981899634b1f1658c2c4c8124b98181b60091363432c61626c84254c8c8db18589b10996303136c51626c66658c2c4d81c5b98185b600913634b2c61626280254c4c0cb184898911b65c638c254c4c4cb08489892996303131c3162626e658c2c4c4025b98985862091353036c61626a88254c4c8db08489a93196303135c11226a6a658c2c4d40c5b51628e254c4c2db08489a925b6303133c012266686d8c2c4cc084b989819630b1333132c6162668a254cccccb084899939963031b3c01226669658c2c4dc004b98981b622b608db08589b93196303137c11626e6a658c2c4dc0c5b98989b630913730b2c61626e09091300";

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    pub(crate) fn text() -> Vec<u8> {
        (0..80)
            .map(|i| format!("level.rounds_{i} = {};\n", i * 7 % 13))
            .collect::<String>()
            .into_bytes()
    }

    #[test]
    fn stored_zlib_is_well_formed() {
        let z = stored(b"abc");
        assert_eq!(&z[..2], &[0x78, 0x01]);
        assert_eq!(z[2], 1);
        assert_eq!(&z[3..7], &[3, 0, 0xFC, 0xFF]);
        assert_eq!(&z[7..10], b"abc");
        assert_eq!(&z[10..], &0x024d0127u32.to_be_bytes());
    }

    #[test]
    fn real_streams_come_out_whole_and_exactly() {
        let want = text();
        let zlib_stream = hex(ZLIB_DYNAMIC);
        assert_eq!(zlib(&zlib_stream, want.len()).unwrap(), want);

        let raw = &zlib_stream[2..zlib_stream.len() - 4];
        assert_eq!(deflate(raw, want.len()).unwrap(), want);

        let fixed = hex(DEFLATE_FIXED);
        assert_eq!(deflate(&fixed, want.len()).unwrap(), want);
        assert!(zlib(&zlib_stream, want.len() - 1).unwrap_err().contains("more than"));

        let mut bad = zlib_stream.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(zlib(&bad, want.len()).unwrap_err().contains("check"));
        assert!(zlib(&zlib_stream[..last], want.len()).unwrap_err().contains("ends before"));
    }

    #[test]
    fn stored_streams_and_their_wrapper_read_back() {
        let data: Vec<u8> = (0..70_000u32).map(|n| (n * 31 % 251) as u8).collect();
        assert_eq!(zlib(&stored(&data), data.len()).unwrap(), data);
        assert_eq!(zlib(&stored(b""), 0).unwrap(), b"");
        assert!(zlib(b"\x78\x9c", 10).is_err() && zlib(b"\x79\x9c\x03\x00", 10).is_err() && zlib(b"\x78\xbb", 10).is_err());
    }

    #[test]
    fn broken_streams_are_refused_and_never_panic() {
        let streams = [hex(ZLIB_DYNAMIC), hex(DEFLATE_FIXED), stored(&text())];
        for stream in &streams {
            for cut in 0..stream.len() {
                let _ = zlib(&stream[..cut], 4096);
                let _ = deflate(&stream[..cut], 4096);
            }

            for at in 0..stream.len() {
                let mut flipped = stream.clone();
                flipped[at] ^= 0x5a;
                let _ = zlib(&flipped, 4096);
                let _ = deflate(&flipped, 4096);
            }
        }

        assert!(deflate(&[0x03, 0x00], 10).is_ok());
        assert!(deflate(&[0x07], 10).unwrap_err().contains("damaged"));

        let noise: Vec<u8> = (0..4096u32).map(|n| (n.wrapping_mul(2654435761) >> 11) as u8).collect();
        let _ = deflate(&noise, 1 << 20);
    }
}
