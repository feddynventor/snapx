/// H264 Annex B parser: split into NAL units and group into Access Units

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NaluType {
    Aud,    // 9  — access unit delimiter
    Sps,    // 7
    Pps,    // 8
    Sei,    // 6
    Idr,    // 5  — VCL, random-access point
    NonIdr, // 1  — VCL, inter-coded
    Other(u8),
}

impl NaluType {
    fn from_byte(b: u8) -> Self {
        match b & 0x1f {
            1 => Self::NonIdr,
            5 => Self::Idr,
            6 => Self::Sei,
            7 => Self::Sps,
            8 => Self::Pps,
            9 => Self::Aud,
            t => Self::Other(t),
        }
    }
}

pub fn is_vcl(t: NaluType) -> bool {
    matches!(t, NaluType::Idr | NaluType::NonIdr)
}

#[derive(Debug, Clone)]
pub struct Nalu {
    pub kind: NaluType,
    /// Raw bytes including the leading 4-byte start code `00 00 00 01`
    pub data: Vec<u8>,
}

/// Split an H264 Annex B byte stream into individual NAL units
/// Each returned `Nalu` includes its 4-byte start code prefix
pub fn split(stream: &[u8]) -> Vec<Nalu> {
    // Collect the byte-offset of every start code (3-byte or 4-byte)
    let mut starts: Vec<usize> = Vec::new();
    let mut i = 0;
    while i + 3 <= stream.len() {
        if stream[i] == 0 && stream[i + 1] == 0 {
            if i + 4 <= stream.len() && stream[i + 2] == 0 && stream[i + 3] == 1 {
                starts.push(i);
                i += 4;
                continue;
            }
            if stream[i + 2] == 1 {
                starts.push(i);
                i += 3;
                continue;
            }
        }
        i += 1;
    }

    let mut nalus = Vec::with_capacity(starts.len());
    for w in starts.windows(2) {
        let (begin, end) = (w[0], w[1]);
        let data = stream[begin..end].to_vec();
        let nal_header_byte = nalu_header_byte(&data);
        nalus.push(Nalu {
            kind: NaluType::from_byte(nal_header_byte),
            data,
        });
    }
    // Last NALU
    if let Some(&begin) = starts.last() {
        let data = stream[begin..].to_vec();
        let nal_header_byte = nalu_header_byte(&data);
        nalus.push(Nalu {
            kind: NaluType::from_byte(nal_header_byte),
            data,
        });
    }

    nalus
}

fn nalu_header_byte(nalu_with_startcode: &[u8]) -> u8 {
    // Skip start code: either 00 00 00 01 or 00 00 01
    let mut i = 0;
    while i < nalu_with_startcode.len() && nalu_with_startcode[i] == 0 {
        i += 1;
    }
    i += 1; // skip the 0x01
    nalu_with_startcode.get(i).copied().unwrap_or(0)
}

/// Group NAL units into Access Units
///
/// Boundary detection (primary method and fallback):
/// 1. **AUD** (NAL type 9) always opens a new AU. When an AUD arrives and
///    the current AU already contains VCL NALUs, the current AU is flushed
///    and the AUD starts the next one
/// 2. **SPS/PPS after VCL**: both parameter sets always precede an IDR frame
///    (for instance a new AU), so they also trigger a flush as a fallback
///
/// This handles streams with multiple slices per frame without needing to parse slice headers
/// Streams with neither AUDs nor inter-frame SPS/PPS would need slice-header parsing (not implemented)
pub fn into_access_units(nalus: Vec<Nalu>) -> Vec<Vec<Nalu>> {
    let mut aus: Vec<Vec<Nalu>> = Vec::new();
    let mut current: Vec<Nalu> = Vec::new();
    let mut current_has_vcl = false;

    for nalu in nalus {
        let is_au_boundary = match nalu.kind {
            // AUD always marks the start of a new AU.
            NaluType::Aud => true,
            // SPS/PPS appearing after VCL signals a new IDR-based AU.
            NaluType::Sps | NaluType::Pps => current_has_vcl,
            _ => false,
        };

        if is_au_boundary && current_has_vcl {
            aus.push(std::mem::take(&mut current));
            current_has_vcl = false;
        }

        if is_vcl(nalu.kind) {
            current_has_vcl = true;
        }
        current.push(nalu);
    }

    if current_has_vcl {
        aus.push(current);
    }

    aus
}

/// Flatten an Access Unit back into a contiguous byte slice
/// full frame-sized heap allocation + memcpy on every push
pub fn au_to_bytes(au: &[Nalu]) -> Vec<u8> {
    au.iter().flat_map(|n| n.data.iter().copied()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldPacking {
    /// `frame_mbs_only_flag = 1`: each AU is a complete frame (progressive or MBAFF frame-coded)
    FrameCoded,
    /// `frame_mbs_only_flag = 0`: each AU is a single field (MBAFF or pure field-coded)
    FieldCoded,
}

pub struct SpsInfo {
    /// `(time_scale, 2 * num_units_in_tick)` from VUI timing_info
    /// AU duration in seconds = denominator / numerator
    /// `None` when `timing_info_present_flag = 0`
    pub au_rate: Option<(u32, u32)>,
    pub field_packing: FieldPacking,
}

/// Parse the first SPS NALU in `nalus` and return VUI timing + field-packing
pub fn parse_sps(nalus: &[Nalu]) -> Option<SpsInfo> {
    use h264_reader::nal::sps::{FrameMbsFlags, SeqParameterSet};
    use h264_reader::rbsp::{BitReader, decode_nal};

    let sps_nalu = nalus.iter().find(|n| n.kind == NaluType::Sps)?;
    // decode_nal expects bytes from the NAL header onward (no start code)
    // It skips the NAL header byte and removes emulation prevention bytes
    let after_sc = sps_nalu.data.iter().position(|&b| b == 0x01)? + 1;
    let nal_with_header = sps_nalu.data.get(after_sc..)?;
    let rbsp = decode_nal(nal_with_header).ok()?;

    let sps =
        SeqParameterSet::from_bits(BitReader::new(std::io::Cursor::new(rbsp.as_ref()))).ok()?;

    let field_packing = match sps.frame_mbs_flags {
        FrameMbsFlags::Frames => FieldPacking::FrameCoded,
        FrameMbsFlags::Fields { .. } => FieldPacking::FieldCoded,
    };

    let au_rate = sps
        .vui_parameters
        .as_ref()
        .and_then(|vui| vui.timing_info.as_ref())
        .map(|t| (t.time_scale, 2 * t.num_units_in_tick));

    Some(SpsInfo {
        au_rate,
        field_packing,
    })
}
