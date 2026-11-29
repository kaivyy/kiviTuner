//! Ported from `ecu_engine_rust::physics::bin_stacker`.
//!
//! Pure physics maths: no I/O, no hardware access, deterministic.
//! Constants and formulas are reproduced from the source; deviations are noted
//! inline. Verified by unit tests with hand-derived expectations, **not** by
//! comparison against a physical ECU.

/// Bin Stacker & Multi-Bank Mirroring Engine.
pub struct BinStacker;

impl BinStacker {
    /// Mirror a smaller binary file into a larger EPROM target chip.
    ///
    /// For example, placing a 16 KB ($6E) bin into a 32 KB (AT29C256) or 64 KB (27C512) chip.
    /// If the high address pin (A14/A15) is floating, tied HIGH, or tied LOW by the vehicle ECU socket,
    /// mirroring guarantees the engine will find identical valid code at any bank location.
    pub fn mirror_binary_to_size(source_bin: &[u8], target_chip_bytes: usize) -> Result<Vec<u8>, &'static str> {
        let src_len = source_bin.len();
        if src_len == 0 {
            return Err("Source binary cannot be empty");
        }
        if target_chip_bytes < src_len {
            return Err("Target chip size must be greater than or equal to source binary size");
        }
        if target_chip_bytes % src_len != 0 {
            return Err("Target chip size must be an exact power-of-two multiple of source binary size");
        }

        let repetitions = target_chip_bytes / src_len;
        let mut output = Vec::with_capacity(target_chip_bytes);
        for _ in 0..repetitions {
            output.extend_from_slice(source_bin);
        }
        Ok(output)
    }

    /// Compile multiple distinct tune binaries into a multi-bank switchable chip layout.
    ///
    /// Parameters:
    /// - `bins`: Ordered slice of individual binary byte slices (e.g. [ValetTune, DailyTune, RaceTune])
    /// - `switch_block_bytes`: Size allocated to each switch position (e.g. 16384 bytes / 16 KB)
    /// - `total_chip_bytes`: Total physical capacity of the EEPROM (e.g. 65536 bytes / 64 KB)
    pub fn stack_multi_bank(
        bins: &[&[u8]],
        switch_block_bytes: usize,
        total_chip_bytes: usize,
    ) -> Result<Vec<u8>, &'static str> {
        if switch_block_bytes == 0 || total_chip_bytes == 0 {
            return Err("Block size and chip size must be non-zero");
        }
        let total_slots = total_chip_bytes / switch_block_bytes;
        if bins.len() > total_slots {
            return Err("Number of input bins exceeds available hardware switch slots");
        }

        let mut output = vec![0xFFu8; total_chip_bytes]; // Pre-fill with blank EPROM state (0xFF)

        for (slot_idx, &bin_data) in bins.iter().enumerate() {
            let slot_offset = slot_idx * switch_block_bytes;
            if bin_data.len() > switch_block_bytes {
                return Err("Input binary exceeds switch block allocation size");
            }

            // If binary is smaller than the block, mirror it within the block
            let repetitions = switch_block_bytes / bin_data.len();
            for rep in 0..repetitions {
                let dest_start = slot_offset + (rep * bin_data.len());
                let dest_end = dest_start + bin_data.len();
                output[dest_start..dest_end].copy_from_slice(bin_data);
            }
        }

        Ok(output)
    }

    /// Split a stacked multi-bank ROM back into its individual component binaries.
    pub fn split_stacked_binary(
        stacked_bin: &[u8],
        single_bin_bytes: usize,
    ) -> Result<Vec<Vec<u8>>, &'static str> {
        if single_bin_bytes == 0 || stacked_bin.is_empty() {
            return Err("Invalid bin size or empty stacked binary");
        }
        if stacked_bin.len() % single_bin_bytes != 0 {
            return Err("Stacked binary length is not an exact multiple of single bin size");
        }

        let count = stacked_bin.len() / single_bin_bytes;
        let mut individual_bins = Vec::with_capacity(count);

        for i in 0..count {
            let start = i * single_bin_bytes;
            let end = start + single_bin_bytes;
            individual_bins.push(stacked_bin[start..end].to_vec());
        }

        Ok(individual_bins)
    }

    /// Compiles multiple binaries into an EPROM image following a `.bsl` [`BslLayout`],
    /// supporting custom erased `fill_byte` and `end_justify` alignment within each slot.
    pub fn stack_with_bsl(bins: &[&[u8]], layout: &BslLayout) -> Result<Vec<u8>, &'static str> {
        if layout.block_size == 0 || layout.output_size == 0 || layout.slots == 0 {
            return Err("BSL layout requires non-zero block_size, output_size, and slots");
        }
        if layout.output_size < layout.block_size.saturating_mul(layout.slots) {
            return Err("BSL output_size is smaller than block_size * slots");
        }
        if bins.len() > layout.slots {
            return Err("Input binary count exceeds BSL layout slots");
        }

        let mut output = vec![layout.fill_byte; layout.output_size];
        for (slot_idx, &bin_data) in bins.iter().enumerate() {
            if bin_data.is_empty() {
                return Err("Input binary in BSL stack cannot be empty");
            }
            if bin_data.len() > layout.block_size {
                return Err("Input binary exceeds BSL layout block_size");
            }
            let slot_base = slot_idx * layout.block_size;
            let write_start = if layout.end_justify {
                slot_base + (layout.block_size - bin_data.len())
            } else {
                slot_base
            };
            output[write_start..write_start + bin_data.len()].copy_from_slice(bin_data);
        }
        Ok(output)
    }

    /// Splits a stacked image back into slot buffers according to [`BslLayout`].
    pub fn split_with_bsl(stacked: &[u8], layout: &BslLayout) -> Result<Vec<Vec<u8>>, &'static str> {
        if layout.block_size == 0 || layout.slots == 0 {
            return Err("BSL layout requires non-zero block_size and slots");
        }
        let required = layout.block_size.saturating_mul(layout.slots);
        if stacked.len() < required {
            return Err("Stacked binary is shorter than BSL layout slot span");
        }
        let mut slots = Vec::with_capacity(layout.slots);
        for i in 0..layout.slots {
            let start = i * layout.block_size;
            slots.push(stacked[start..start + layout.block_size].to_vec());
        }
        Ok(slots)
    }
}

/// Binary Stacker Layout (`.bsl`) configuration describing block stacking parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BslLayout {
    pub name: String,
    pub block_size: usize,
    pub output_size: usize,
    pub fill_byte: u8,
    pub end_justify: bool,
    pub slots: usize,
}

fn parse_bsl_u8(val: &str) -> Option<u8> {
    let t = val.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u8>().ok()
    }
}

fn parse_bsl_usize(val: &str) -> Option<usize> {
    let t = val.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        usize::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<usize>().ok()
    }
}

/// Parses an INI-style `.bsl` Bin Stacker Layout document.
pub fn parse_bsl_layout(input: &str) -> Result<BslLayout, String> {
    let mut name = "Custom Stack Layout".to_string();
    let mut block_size: Option<usize> = None;
    let mut output_size: Option<usize> = None;
    let mut fill_byte: u8 = 0xFF;
    let mut end_justify = false;
    let mut slots: Option<usize> = None;
    let mut saw_header = false;

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.eq_ignore_ascii_case("[BinStacker]") {
            saw_header = true;
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "name" => name = val.to_string(),
            "blocksize" | "block_size" => {
                block_size = parse_bsl_usize(val);
            }
            "outputsize" | "output_size" => {
                output_size = parse_bsl_usize(val);
            }
            "fillbyte" | "fill_byte" => {
                fill_byte = parse_bsl_u8(val)
                    .ok_or_else(|| format!("Invalid FillByte value '{val}' in .bsl"))?;
            }
            "endjustify" | "end_justify" => {
                end_justify = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
            }
            "slots" | "blocks" => {
                slots = parse_bsl_usize(val);
            }
            _ => {}
        }
    }

    let block_size = block_size.ok_or_else(|| "Missing BlockSize in .bsl layout".to_string())?;
    let output_size = output_size.ok_or_else(|| "Missing OutputSize in .bsl layout".to_string())?;
    if !saw_header && block_size == 0 {
        return Err("Unrecognized .bsl layout header".to_string());
    }
    let slots = slots.unwrap_or_else(|| output_size.checked_div(block_size).unwrap_or(0));
    if block_size == 0 || output_size == 0 || slots == 0 {
        return Err("BlockSize, OutputSize, and Slots must be positive".to_string());
    }

    Ok(BslLayout {
        name,
        block_size,
        output_size,
        fill_byte,
        end_justify,
        slots,
    })
}

/// Serializes a [`BslLayout`] to an INI `.bsl` document.
pub fn serialize_bsl_layout(layout: &BslLayout) -> String {
    format!(
        "[BinStacker]\nName={}\nBlockSize={}\nOutputSize={}\nFillByte=0x{:02X}\nEndJustify={}\nSlots={}\n",
        layout.name.replace(['\r', '\n'], " "),
        layout.block_size,
        layout.output_size,
        layout.fill_byte,
        if layout.end_justify { 1 } else { 0 },
        layout.slots
    )
}
