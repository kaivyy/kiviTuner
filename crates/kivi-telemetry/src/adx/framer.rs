use super::model::{FrameChecksumType, FramingMode};

/// Streaming Serial Packet Synchronizer & Decoder.
pub struct AdxFramer {
    pub mode: FramingMode,
    pub checksum_type: FrameChecksumType,
    rx_buffer: Vec<u8>,
}

impl AdxFramer {
    pub fn new(mode: FramingMode, checksum_type: FrameChecksumType) -> Self {
        Self {
            mode,
            checksum_type,
            rx_buffer: Vec::with_capacity(1024),
        }
    }

    /// Ingest newly arrived raw serial bytes from UART COM port.
    pub fn push_bytes(&mut self, incoming: &[u8]) {
        self.rx_buffer.extend_from_slice(incoming);
    }

    /// Attempt to extract next validated packet payload from internal buffer.
    pub fn poll_next_packet(&mut self) -> Option<Vec<u8>> {
        match &self.mode {
            FramingMode::StaticLength(expected_len) => {
                if self.rx_buffer.len() < *expected_len {
                    return None;
                }
                let packet: Vec<u8> = self.rx_buffer.drain(0..*expected_len).collect();
                if self.validate_checksum(&packet) {
                    Some(packet)
                } else {
                    None
                }
            }
            FramingMode::HeaderFooter {
                header,
                footer,
                body_length,
            } => {
                let total_expected = header
                    .len()
                    .checked_add(*body_length)
                    .and_then(|n| n.checked_add(footer.len()))?;
                if total_expected == 0 || self.rx_buffer.len() < total_expected {
                    return None;
                }

                // Scan for header + matching footer sequence, validating checksum before consuming.
                let mut i = 0usize;
                while i <= self.rx_buffer.len().saturating_sub(total_expected) {
                    if &self.rx_buffer[i..i + header.len()] == header.as_slice() {
                        let footer_pos = i + header.len() + *body_length;
                        if &self.rx_buffer[footer_pos..footer_pos + footer.len()] == footer.as_slice()
                        {
                            let body_start = i + header.len();
                            let body_end = body_start + *body_length;
                            let valid = self.validate_checksum(&self.rx_buffer[body_start..body_end]);
                            if valid {
                                let body = self.rx_buffer[body_start..body_end].to_vec();
                                self.rx_buffer.drain(0..i + total_expected);
                                return Some(body);
                            }
                            // False sync match: advance past one byte and keep searching without losing real frames.
                            self.rx_buffer.drain(0..i + 1);
                            i = 0;
                            if self.rx_buffer.len() < total_expected {
                                return None;
                            }
                            continue;
                        }
                    }
                    i += 1;
                }

                let trim_limit = total_expected.max(2048);
                if self.rx_buffer.len() > trim_limit {
                    let drop_count = self.rx_buffer.len() - trim_limit / 2;
                    self.rx_buffer.drain(0..drop_count);
                }
                None
            }
        }
    }

    fn validate_checksum(&self, body: &[u8]) -> bool {
        if body.is_empty() {
            return false;
        }
        match self.checksum_type {
            FrameChecksumType::None => true,
            FrameChecksumType::Sum8Modulo256 => {
                let data_len = body.len() - 1;
                let sum: u32 = body[0..data_len].iter().map(|&b| b as u32).sum();
                let chk = (sum & 0xFF) as u8;
                chk == body[data_len]
            }
            FrameChecksumType::TwoComplementSum => {
                let data_len = body.len() - 1;
                let sum: u32 = body[0..data_len].iter().map(|&b| b as u32).sum();
                let chk = ((0x100 - (sum & 0xFF)) & 0xFF) as u8;
                chk == body[data_len]
            }
            FrameChecksumType::XorLrc => {
                let data_len = body.len() - 1;
                let mut xor = 0u8;
                for &b in &body[0..data_len] {
                    xor ^= b;
                }
                xor == body[data_len]
            }
        }
    }
}

