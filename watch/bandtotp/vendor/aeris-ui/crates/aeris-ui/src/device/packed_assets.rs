//! 分块还原原始位图。

pub const BLOCK_SIZE: usize = 8192;
#[cfg(all(
    not(target_arch = "wasm32"),
    any(
        test,
        feature = "band-10-pro",
        feature = "band-11",
        feature = "redmi-watch-6"
    )
))]
pub const ENCODED_BLOCK_SIZE: usize = (1 << 14) - 1;

fn tagged_uint<const N: usize>(data: &mut &[u8]) -> Option<usize> {
    let bytes = data.first_chunk::<N>()?;
    let mut value = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        if byte & 0x80 == 0 {
            return None;
        }
        value |= usize::from(byte & 127) << (7 * index);
    }
    *data = data.get(N..)?;
    Some(value)
}

pub fn decoded_len(mut data: &[u8]) -> Option<usize> {
    tagged_uint::<3>(&mut data).filter(|&size| size > 12)
}

fn byte(input: &mut &[u8]) -> Option<u8> {
    let (&value, rest) = input.split_first()?;
    *input = rest;
    if value != 0xff {
        return Some(value);
    }
    let (&code, rest) = input.split_first()?;
    *input = rest;
    match code {
        1 => Some(0x0c),
        2 => Some(0x1c),
        3 => Some(0xff),
        _ => None,
    }
}

fn count(input: &mut &[u8], prefix: u8) -> Option<usize> {
    let mut length = usize::from(prefix);
    if prefix == 15 {
        loop {
            let next = byte(input)?;
            length = length.checked_add(usize::from(next))?;
            if next != 255 {
                break;
            }
        }
    }
    Some(length)
}

fn block(mut input: &[u8], output: &mut [u8]) -> Option<()> {
    let mut position = 0usize;
    while !input.is_empty() {
        let token = byte(&mut input)?;
        let literals = count(&mut input, token >> 4)?;
        let end = position.checked_add(literals)?;
        for dst in output.get_mut(position..end)? {
            *dst = byte(&mut input)?;
        }
        position = end;
        if input.is_empty() {
            return (position == output.len()).then_some(());
        }
        let low = byte(&mut input)?;
        let high = byte(&mut input)?;
        let offset = usize::from(u16::from_le_bytes([low, high]));
        if offset == 0 || offset > position {
            return None;
        }
        let length = count(&mut input, token & 15)?.checked_add(4)?;
        let end = position.checked_add(length)?;
        if end > output.len() {
            return None;
        }
        for index in position..end {
            output[index] = output[index - offset];
        }
        position = end;
    }
    None
}

fn decode_block(encoded: &[u8], chunk: &mut [u8], mode: u8, stride: usize) -> Option<()> {
    block(encoded, chunk)?;
    let shift = match mode {
        0 => chunk.len(),
        1 => 4,
        2 => stride,
        _ => return None,
    };
    for index in shift..chunk.len() {
        chunk[index] = chunk[index].wrapping_add(chunk[index - shift]);
    }
    Some(())
}

pub fn decode(
    mut data: &[u8],
    scratch: &mut [u8],
    mut emit: impl FnMut(&mut [u8]) -> Option<()>,
) -> Option<()> {
    let mut size = decoded_len(data)?;
    data = data.get(3..)?;
    let stride = tagged_uint::<2>(&mut data)?;
    if stride == 0 || stride % 4 != 0 {
        return None;
    }
    while size > 0 {
        let length = tagged_uint::<2>(&mut data)?;
        let (&mode, payload) = data.split_first()?;
        let (encoded, next) = payload.split_at_checked(length)?;
        let chunk = scratch.get_mut(..size.min(BLOCK_SIZE))?;
        decode_block(encoded, chunk, mode, stride)?;
        emit(chunk)?;
        size -= chunk.len();
        data = next;
    }
    data.is_empty().then_some(())
}

#[cfg(all(
    not(target_arch = "wasm32"),
    any(
        test,
        feature = "band-10-pro",
        feature = "band-11",
        feature = "redmi-watch-6"
    )
))]
pub fn decode_stream(
    mut read: impl FnMut(&mut [u8]) -> Option<()>,
    encoded: &mut [u8],
    scratch: &mut [u8],
    mut emit: impl FnMut(&mut [u8]) -> Option<()>,
) -> Option<()> {
    let mut header = [0; 5];
    read(&mut header)?;
    let mut size = decoded_len(&header)?;
    let stride = tagged_uint::<2>(&mut &header[3..])?;
    if stride == 0 || stride % 4 != 0 {
        return None;
    }
    while size > 0 {
        let mut prefix = [0; 3];
        read(&mut prefix)?;
        let length = tagged_uint::<2>(&mut prefix.as_slice())?;
        let payload = encoded.get_mut(..length)?;
        read(payload)?;
        let chunk = scratch.get_mut(..size.min(BLOCK_SIZE))?;
        decode_block(payload, chunk, prefix[2], stride)?;
        emit(chunk)?;
        size -= chunk.len();
    }
    Some(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const PACKED: &[u8] = include_bytes!("../../assets/timer-detail-track.bin.lz4");

    fn stream(mut input: &[u8], mut emit: impl FnMut(&mut [u8]) -> Option<()>) -> Option<()> {
        decode_stream(
            |buffer| {
                let (prefix, rest) = input.split_at_checked(buffer.len())?;
                buffer.copy_from_slice(prefix);
                input = rest;
                Some(())
            },
            &mut [0; ENCODED_BLOCK_SIZE],
            &mut [0; BLOCK_SIZE],
            |chunk| emit(chunk),
        )?;
        input.is_empty().then_some(())
    }

    #[test]
    fn stream_matches_slice_decoder_across_blocks() {
        let mut expected = Vec::new();
        decode(PACKED, &mut [0; BLOCK_SIZE], |chunk| {
            expected.extend_from_slice(chunk);
            Some(())
        })
        .unwrap();
        assert!(expected.len() > BLOCK_SIZE);
        let mut actual = Vec::new();
        stream(PACKED, |chunk| {
            actual.extend_from_slice(chunk);
            Some(())
        })
        .unwrap();
        assert_eq!(expected, actual);
    }

    #[test]
    fn stream_rejects_truncation_and_trailing_data() {
        for size in [4, 7, PACKED.len() - 1] {
            assert_eq!(stream(&PACKED[..size], |_| Some(())), None);
        }
        let mut trailing = PACKED.to_vec();
        trailing.push(0);
        assert_eq!(stream(&trailing, |_| Some(())), None);
    }
}
