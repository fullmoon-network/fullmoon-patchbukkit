//! Paper 26.3 clientbound packet IDs on a Pumpkin 26.4 connection.
//! Full protocol 777 (144 packets) versus 778 (145 packets) mapping shows
//! `minecraft:add_entity_motion` inserted at ID 2. IDs 0..=1 are unchanged and
//! every remaining Paper clientbound ID shifts by +1. The stack updates
//! below also carry a version-specific item registry ID inside their payload.
use std::borrow::Cow;

fn read_varint(data: &[u8]) -> Option<(u32, usize)> {
    let mut value = 0u32;
    for (index, byte) in data.iter().copied().take(5).enumerate() {
        value |= u32::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index + 1));
        }
    }
    None
}

fn write_varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

// Generated from protocol 777 and 778 registries by item key; do not use a global offset.
fn item_264(id: u32) -> Option<u32> {
    match id {
        0..=11 => Some(id),
        12..=412 => Some(id + 12),
        413..=506 => Some(id + 16),
        507..=597 => Some(id + 17),
        598..=786 => Some(id + 22),
        787..=1132 => Some(id + 23),
        1133..=1325 => Some(id + 24),
        1326..=1467 => Some(id + 25),
        1468..=1570 => Some(id + 26),
        1571..=1657 => Some(id + 28),
        _ => None,
    }
}

// Paper codecs write a VarInt container and state, a big-endian i16 slot,
// then a stack. Player inventory uses only a VarInt slot; cursor has none.
// Never scan component data for item-like bytes, or interpret a multi-stack
// container as a single slot. Pumpkin's own slot packets bypass this adapter.
fn single_stack_id(packet_id: u32, payload: &[u8]) -> Option<(usize, usize, u32)> {
    let mut offset = 0;
    let mut next = || {
        let (value, width) = read_varint(payload.get(offset..)?)?;
        offset += width;
        Some(value)
    };
    match packet_id {
        20 => {
            next()?;
            next()?;
            offset += 2;
        }
        98 => (),
        110 => {
            next()?;
        }
        _ => return None,
    }
    let (count, width) = read_varint(payload.get(offset..)?)?;
    if count == 0 {
        return None;
    }
    offset += width;
    let (id, width) = read_varint(payload.get(offset..)?)?;
    let end = offset + width;
    // A non-empty stack also needs both component counts.
    let (_, n) = read_varint(payload.get(end..)?)?;
    read_varint(payload.get(end + n..)?)?;
    let mapped = item_264(id)?;
    (mapped != id).then_some((offset, end, mapped))
}

// A player window has 46 stacks followed by the carried stack. There is no
// length prefix around each stack. Only translate when every boundary can be
// proven; an unsupported component must not leave a partly translated packet.
fn take_vi(input: &mut &[u8]) -> Option<u32> {
    let (value, width) = read_varint(input)?;
    if (width == 5 && input[4] > 7) || (width > 1 && input[width - 1] == 0) {
        return None;
    }
    *input = &input[width..];
    Some(value)
}

fn skip_utf(input: &mut &[u8]) -> Option<()> {
    let size = u16::from_be_bytes(input.get(..2)?.try_into().ok()?);
    *input = input.get(2 + usize::from(size)..)?;
    Some(())
}

// Network NBT subset used by Bukkit public values and ID4 display names.
// Skip by declared lengths, never by searching for an item ID or a zero byte.
fn skip_tag(input: &mut &[u8], kind: u8, depth: u8) -> Option<()> {
    match kind {
        1 => *input = input.get(1..)?,
        8 => skip_utf(input)?,
        10 if depth < 8 => loop {
            let child = *input.first()?;
            *input = &input[1..];
            if child == 0 {
                break;
            }
            skip_utf(input)?;
            skip_tag(input, child, depth + 1)?;
        },
        _ => return None,
    }
    Some(())
}

fn player_content(payload: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut input = payload;
    if take_vi(&mut input)? != 0 || take_vi(&mut input)? > 32767 || take_vi(&mut input)? != 46 {
        return None;
    }
    let mut copied = 0;
    for _ in 0..=46 {
        if take_vi(&mut input)? == 0 {
            continue;
        }
        let start = payload.len() - input.len();
        let item = item_264(take_vi(&mut input)?)?;
        out.extend_from_slice(&payload[copied..start]);
        write_varint(item, out);
        copied = payload.len() - input.len();
        let added = take_vi(&mut input)?;
        let removed = take_vi(&mut input)?;
        if added > 3 || removed > 256 {
            return None;
        }
        for _ in 0..added {
            match take_vi(&mut input)? {
                4 => (), // unbreakable
                0 | 6 => {
                    // custom data or custom name
                    let kind = *input.first()?;
                    input = &input[1..];
                    skip_tag(&mut input, kind, 0)?;
                }
                _ => return None,
            }
        }
        for _ in 0..removed {
            take_vi(&mut input)?;
        }
    }
    if !input.is_empty() {
        return None;
    }
    out.extend_from_slice(&payload[copied..]);
    Some(())
}

// Respawn changed in 26.4 as well as its packet ID: the hashed seed and
// debug-world flag were removed. Paper still serializes 26.3. Validate the
// whole old layout before removing exactly those fields; do not send a
// shifted seed as the client's mode, even if Pumpkin sends a later respawn.
fn respawn_264(payload: &[u8]) -> Option<Vec<u8>> {
    fn flag(input: &mut &[u8]) -> Option<()> {
        if *input.first()? > 1 { return None; }
        *input = &input[1..];
        Some(())
    }
    fn name(input: &mut &[u8]) -> Option<()> {
        let len = take_vi(input)? as usize;
        if len == 0 || len > 256 { return None; }
        let value = input.get(..len)?;
        if !value.contains(&b':') || !value.iter().all(|c|
            c.is_ascii_lowercase() || c.is_ascii_digit() || b"_:/.-".contains(c)) {
            return None;
        }
        *input = &input[len..];
        Some(())
    }
    let mut input = payload;
    take_vi(&mut input)?; // dimension type
    name(&mut input)?;
    let seed = payload.len() - input.len();
    input = input.get(8..)?;
    let modes = payload.len() - input.len();
    if take_vi(&mut input)? > 3 || take_vi(&mut input)? > 4 { return None; }
    let debug = payload.len() - input.len();
    flag(&mut input)?; // removed debug
    let flat = payload.len() - input.len();
    flag(&mut input)?;
    let death = *input.first()?;
    flag(&mut input)?;
    if death == 1 {
        name(&mut input)?;
        input = input.get(8..)?;
    }
    take_vi(&mut input)?; // portal cooldown
    // Sea level is a signed VarInt, including negative levels. Preserve its
    // canonical two's-complement bytes, not a guessed positive-only range.
    let (level, width) = read_varint(input)?;
    if (width == 5 && input[4] > 15) || (width > 1 && input[width - 1] == 0) {
        return None;
    }
    let _ = level;
    input = input.get(width..)?;
    if input.len() != 1 || input[0] > 3 { return None; }
    let mut out = Vec::with_capacity(payload.len() - 9);
    out.extend_from_slice(&payload[..seed]);
    out.extend_from_slice(&payload[modes..debug]);
    out.extend_from_slice(&payload[flat..]);
    Some(out)
}

// Pumpkin owns the pending teleport and its confirmation ID. A Paper
// teleport0 also emits a virtual-channel position before EntityBridge
// commits the destination through player.teleport. Publishing both makes
// clients acknowledge an ID Pumpkin never issued (or already consumed).
// Only filter the Paper 777 raw path, never Pumpkin's own position packet
// or the independent player_rotation packet (Paper ID 74).
pub fn paper_outbound(data: &[u8], target_264: bool) -> Option<Cow<'_, [u8]>> {
    if target_264 && matches!(read_varint(data), Some((73, _))) {
        return None;
    }
    if target_264 {
        if let Some((84, consumed)) = read_varint(data) {
            let payload = respawn_264(&data[consumed..])?;
            let mut packet = vec![85];
            packet.extend_from_slice(&payload);
            return Some(Cow::Owned(packet));
        }
    }
    Some(clientbound_packet(data, target_264))
}

pub fn clientbound_packet(data: &[u8], target_264: bool) -> Cow<'_, [u8]> {
    if !target_264 || data.is_empty() {
        return Cow::Borrowed(data);
    }
    let Some((packet_id, consumed)) = read_varint(data) else {
        return Cow::Borrowed(data);
    };
    let target_id = match packet_id {
        0 | 1 => packet_id,
        2..=143 => packet_id + 1,
        _ => return Cow::Borrowed(data),
    };
    if target_id == packet_id {
        return Cow::Borrowed(data);
    }
    let mut packet = Vec::with_capacity(data.len() + 1);
    write_varint(target_id, &mut packet);
    let payload = &data[consumed..];
    if packet_id == 18 {
        let header = packet.len();
        if player_content(payload, &mut packet).is_none() {
            packet.truncate(header);
            packet.extend_from_slice(payload);
        }
    } else if let Some((start, end, mapped)) = single_stack_id(packet_id, payload) {
        packet.extend_from_slice(&payload[..start]);
        write_varint(mapped, &mut packet);
        packet.extend_from_slice(&payload[end..]);
    } else {
        packet.extend_from_slice(payload);
    }
    Cow::Owned(packet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respawn_removes_only_seed_and_debug_for_264() {
        for mode in 0..=3u8 {
            for previous in 0..=4u8 {
                for death in [false, true] {
                    for negative in [false, true] {
                        let mut old = vec![84, 0, 19];
                        old.extend_from_slice(b"minecraft:overworld");
                        let mut expected = old.clone();
                        expected[0] = 85;
                        old.extend_from_slice(&[0x7a, 0x0b, 0x81, 0xa1, 0xf5, 0x70, 0x55, 0xaf]);
                        old.extend_from_slice(&[mode, previous, 1]);
                        expected.extend_from_slice(&[mode, previous]);
                        let mut tail = vec![1, u8::from(death)];
                        if death {
                            tail.push(19); tail.extend_from_slice(b"minecraft:overworld");
                            tail.extend_from_slice(&[0x55; 8]);
                        }
                        tail.push(0);
                        write_varint(if negative { (-63i32) as u32 } else { 63 }, &mut tail);
                        tail.push(3);
                        old.extend_from_slice(&tail);expected.extend_from_slice(&tail);
                        assert_eq!(paper_outbound(&old, true).unwrap().as_ref(), expected);
                        assert_eq!(paper_outbound(&old, false).unwrap().as_ref(), old);
                        for end in 1..old.len() { assert!(paper_outbound(&old[..end], true).is_none()); }
                        let mut extra = old.clone();extra.push(0);
                        assert!(paper_outbound(&extra, true).is_none());
                    }
                }
            }
        }
    }

    fn content(a: &[u8], b: &[u8]) -> Vec<u8> {
        let mut data = vec![18, 0, 0x81, 1, 46];
        data.extend_from_slice(&[0; 36]);
        data.push(2);
        data.extend_from_slice(a);
        // An item-like byte sequence inside a nested tag must remain untouched.
        data.extend_from_slice(&[
            2, 0, 0, 10, 10, 0, 1, 65, 8, 0, 1, 66, 0, 2, 0xf8, 7, 0, 0, 6, 8, 0, 1, 67,
        ]);
        data.push(1);
        data.extend_from_slice(b);
        data.extend_from_slice(&[1, 0, 4]);
        data.extend_from_slice(&[0; 8]);
        data.push(1); // carried item
        data.extend_from_slice(a);
        data.extend_from_slice(&[0, 1, 4]);
        data
    }

    #[test]
    fn only_the_engine_issues_teleport_ids_on_778() {
        for id in [1, 2, 128, 16384] {
            let mut position = vec![73];
            write_varint(id, &mut position);
            position.extend_from_slice(&[0; 60]);
            assert_eq!(paper_outbound(&position, true), None);
            assert_eq!(paper_outbound(&position, false).unwrap().as_ref(), position);
        }
        for id in [72, 74] {
            let mut packet = vec![id; 11];
            let mapped = paper_outbound(&packet, true).unwrap().into_owned();
            packet[0] += 1;
            assert_eq!(mapped, packet);
        }
    }

    #[test]
    fn maps_player_contents_and_carried_stack_without_touching_tags() {
        let packet = content(&[0xf8, 7], &[120]);
        let mut expected = content(&[0x8f, 8], &[0x84, 1]);
        expected[0] = 19;
        assert_eq!(&*clientbound_packet(&packet, true), expected);
        assert_eq!(&*clientbound_packet(&packet, false), packet);
    }

    #[test]
    fn never_partially_maps_an_unknown_or_incomplete_window() {
        let packet = content(&[0xf8, 7], &[120]);
        for end in 1..packet.len() {
            assert_eq!(
                &clientbound_packet(&packet[..end], true)[1..],
                &packet[1..end]
            );
        }
        let mut invalid = packet.clone();
        invalid.push(0);
        assert_eq!(&clientbound_packet(&invalid, true)[1..], &invalid[1..]);
        for (index, value) in [(1, 1), (4, 45), (47, 9), (packet.len() - 15, 99)] {
            let mut bad = packet.clone();
            bad[index] = value;
            assert_eq!(&clientbound_packet(&bad, true)[1..], &bad[1..]);
        }
    }

    #[test]
    fn remaps_only_the_registry_id_on_single_stack_updates() {
        for prefix in [&[20, 0, 0x81, 1, 0, 36][..], &[110, 0], &[98]] {
            let mut packet = prefix.to_vec();
            packet.extend_from_slice(&[2, 0xf8, 7, 1, 0, 0, 10, 0]); // 1016 + custom data
            let mut expected = packet.clone();
            expected[0] += 1;
            expected[prefix.len() + 1..prefix.len() + 3].copy_from_slice(&[0x8f, 8]); // 1039
            assert_eq!(&*clientbound_packet(&packet, true), expected);
            assert_eq!(&*clientbound_packet(&packet, false), packet);
        }
        assert_eq!(
            &*clientbound_packet(&[20, 0, 1, 0, 36, 1, 0x81, 8, 0, 0], true),
            &[21, 0, 1, 0, 36, 1, 0x98, 8, 0, 0]
        );
        for input in [
            &[110, 1, 0][..],
            &[20, 0, 1, 0, 36, 1, 0x81, 8, 0],
            &[98, 1, 0xff, 0x7f, 0, 0],
            &[18, 0, 0, 1, 1, 0x81, 8, 0, 0, 0],
        ] {
            assert_eq!(&clientbound_packet(input, true)[1..], &input[1..]);
        }
    }

    #[test]
    fn maps_full_paper_26_3_clientbound_registry() {
        assert!(matches!(
            clientbound_packet(&[0, 99], true),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            clientbound_packet(&[1, 99], true),
            Cow::Borrowed(_)
        ));
        for packet_id in 2..=143u32 {
            let mut input = Vec::new();
            write_varint(packet_id, &mut input);
            input.extend_from_slice(&[0xaa, 0x55]);
            let actual = clientbound_packet(&input, true);
            let mut expected = Vec::new();
            write_varint(packet_id + 1, &mut expected);
            expected.extend_from_slice(&[0xaa, 0x55]);
            assert_eq!(&*actual, &expected);
        }
    }

    #[test]
    fn remaps_observed_entity_event_and_varint_width_boundary() {
        let event = [34, 0, 0, 0, 0x79, 0x1c];
        assert_eq!(
            &*clientbound_packet(&event, true),
            &[35, 0, 0, 0, 0x79, 0x1c]
        );
        let id_127 = [0x7f, 0xaa];
        assert_eq!(&*clientbound_packet(&id_127, true), &[0x80, 0x01, 0xaa]);
        let id_128 = [0x80, 0x01, 0xaa];
        assert_eq!(&*clientbound_packet(&id_128, true), &[0x81, 0x01, 0xaa]);
        let id_143 = [0x8f, 0x01, 0xaa];
        assert_eq!(&*clientbound_packet(&id_143, true), &[0x90, 0x01, 0xaa]);
    }

    #[test]
    fn preserves_non_264_unknown_and_invalid_inputs() {
        for packet_id in [0u8, 1, 2, 34, 127, 143, 200, 255] {
            let input = [packet_id, 128, 1];
            assert_eq!(&*clientbound_packet(&input, false), input);
        }
        for packet_id in [144u8, 200, 255] {
            let input = [packet_id, 128, 1];
            assert!(matches!(clientbound_packet(&input, true), Cow::Borrowed(_)));
        }
        let truncated = [0x80, 0x80, 0x80, 0x80, 0x80];
        assert!(matches!(
            clientbound_packet(&truncated, true),
            Cow::Borrowed(_)
        ));
        assert!(clientbound_packet(&[], true).is_empty());
    }
}
