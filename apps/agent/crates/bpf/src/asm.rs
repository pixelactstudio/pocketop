//! A small assembler for eBPF.
//! <https://docs.kernel.org/bpf/standardization/instruction-set.html>

use std::os::fd::{AsRawFd, BorrowedFd};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Instruction {
    pub code: u8,
    /// The target in the low half, the source in the high half.
    pub registers: u8,
    pub offset: i16,
    pub value: i32,
}

/// Helpers and memory reads leave their result in `R0` and destroy `R1` to `R5`. `R6` to `R9` keep
/// their value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Register {
    R0,
    R1,
    R2,
    R3,
    R4,
    R6 = 6,
    R7,
    R8,
    R9,
    /// The end of the 512 bytes of stack. Read only.
    Stack,
}
use Register::*;

/// How many bytes to read or write.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum Size {
    Word = 0x00,
    Half = 0x08,
    Double = 0x18,
}

/// Calculations with all 64 bits.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum Math {
    Add = 0x07,
    ShiftLeft = 0x67,
    ShiftRight = 0x77,
    ShiftRightSigned = 0xc7,
}

/// Comparisons of all 64 bits.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum If {
    Equal = 0x15,
    Greater = 0x25,
    NotEqual = 0x55,
    SignedLessOrEqual = 0xd5,
    /// Any of the given bits is set.
    Has = 0x45,
}

/// Functions of the kernel, from `bpf-helpers(7)`.
#[derive(Debug, Clone, Copy)]
#[repr(i32)]
pub enum Helper {
    MapLookup = 1,
    MapUpdate = 2,
    MapDelete = 3,
    CurrentProcessAndThread = 14,
    ReadKernel = 113,
    /// Up to the first zero.
    ReadKernelText = 115,
    /// In nanoseconds, also those that it was asleep.
    TimeSinceBoot = 125,
    /// Passes something on to whoever reads the list.
    Write = 127,
}

#[derive(Clone, Copy)]
pub struct Label(usize);

#[derive(Default)]
pub struct Assembler {
    code: Vec<Instruction>,
    /// Where each label is.
    labels: Vec<Option<usize>>,
    jumps: Vec<(usize, Label)>,
}

impl Assembler {
    fn push(&mut self, code: u8, to: Register, from: Register, offset: i16, value: i32) {
        self.code.push(Instruction {
            code,
            registers: (from as u8) << 4 | to as u8,
            offset,
            value,
        });
    }

    pub fn copy(&mut self, to: Register, from: Register) {
        self.push(0xbf, to, from, 0, 0);
    }

    pub fn set(&mut self, to: Register, value: i32) {
        self.push(0xb7, to, R0, 0, value);
    }

    pub fn math(&mut self, operation: Math, to: Register, value: i32) {
        self.push(operation as u8, to, R0, 0, value);
    }

    pub fn add(&mut self, to: Register, from: Register) {
        self.push(0x0f, to, from, 0, 0);
    }

    pub fn subtract(&mut self, to: Register, from: Register) {
        self.push(0x1f, to, from, 0, 0);
    }

    /// With the low 32 bits. The high ones become zero.
    pub fn subtract_32(&mut self, to: Register, from: Register) {
        self.push(0x1c, to, from, 0, 0);
    }

    pub fn load(&mut self, size: Size, to: Register, base: Register, offset: i16) {
        self.push(0x61 | size as u8, to, base, offset, 0);
    }

    pub fn store(&mut self, size: Size, base: Register, offset: i16, from: Register) {
        self.push(0x63 | size as u8, base, from, offset, 0);
    }

    pub fn store_value(&mut self, size: Size, base: Register, offset: i16, value: i32) {
        self.push(0x62 | size as u8, base, R0, offset, value);
    }

    /// Adds to 8 bytes in memory, safe against other processors.
    pub fn add_atomic(&mut self, base: Register, offset: i16, from: Register) {
        self.push(0xdb, base, from, offset, 0);
    }

    pub fn load_map(&mut self, to: Register, map: BorrowedFd) {
        // The source 1 says that the value is a file descriptor of a map.
        self.push(0x18, to, R1, 0, map.as_raw_fd());
        self.push(0, R0, R0, 0, 0);
    }

    /// Sets a register to a place on the stack.
    pub fn stack_address(&mut self, to: Register, offset: i16) {
        self.copy(to, Stack);
        self.math(Math::Add, to, offset.into());
    }

    pub fn call(&mut self, helper: Helper) {
        self.push(0x85, R0, R0, 0, helper as i32);
    }

    /// Copies kernel memory to the stack. What cannot be read becomes zero.
    pub fn read_kernel(&mut self, to: i16, size: i32, base: Register, offset: i32) {
        self.copy(R3, base);
        self.math(Math::Add, R3, offset);
        self.stack_address(R1, to);
        self.set(R2, size);
        self.call(Helper::ReadKernel);
    }

    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() - 1)
    }

    pub fn place(&mut self, label: Label) {
        self.labels[label.0] = Some(self.code.len());
    }

    pub fn jump(&mut self, label: Label) {
        self.jumps.push((self.code.len(), label));
        self.push(0x05, R0, R0, 0, 0);
    }

    pub fn jump_if(&mut self, left: Register, condition: If, right: i32, label: Label) {
        self.jumps.push((self.code.len(), label));
        self.push(condition as u8, left, R0, 0, right);
    }

    pub fn jump_if_different(&mut self, left: Register, right: Register, label: Label) {
        self.jumps.push((self.code.len(), label));
        self.push(0x5d, left, right, 0, 0);
    }

    pub fn exit(&mut self) {
        self.set(R0, 0);
        self.push(0x95, R0, R0, 0, 0);
    }

    pub fn finish(mut self) -> Vec<Instruction> {
        for (at, label) in self.jumps {
            let target = self.labels[label.0].expect("a label without a place");
            self.code[at].offset = (target - at - 1) as i16;
        }
        self.code
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;

    /// The expected bytes are what LLVM's assembler makes of the same instructions.
    #[test]
    fn encodes_like_llvm() {
        let file = std::fs::File::open("/dev/null").unwrap();
        let mut a = Assembler::default();
        let end = a.label();
        a.copy(R8, R1);
        a.set(R2, 24);
        a.math(Math::Add, R1, -24);
        a.math(Math::ShiftLeft, R7, 32);
        a.math(Math::ShiftRight, R0, 32);
        a.math(Math::ShiftRightSigned, R7, 32);
        a.add(R7, R2);
        a.subtract(R7, R2);
        a.subtract_32(R7, R2);
        a.load(Size::Double, R8, R1, 104);
        a.load(Size::Word, R7, Stack, -72);
        a.load(Size::Half, R1, Stack, -72);
        a.store(Size::Double, Stack, -64, R0);
        a.store(Size::Word, Stack, -8, R0);
        a.store_value(Size::Double, Stack, -24, 0);
        a.store_value(Size::Word, Stack, -16, 0xffff_0000_u32 as i32);
        a.add_atomic(R0, 8, R7);
        a.call(Helper::ReadKernel);
        a.jump_if(R0, If::Equal, 0, end);
        a.jump_if(R7, If::Greater, 9, end);
        a.jump_if(R9, If::NotEqual, 0, end);
        a.jump_if(R7, If::SignedLessOrEqual, 0, end);
        a.jump_if(R1, If::Has, 2, end);
        a.jump_if_different(R1, R9, end);
        a.jump(end);
        a.place(end);
        a.exit();
        let code: Vec<[u8; 8]> = a.finish().iter().map(bytes).collect();
        let expected = [
            [0xbf, 0x18, 0, 0, 0, 0, 0, 0],
            [0xb7, 0x02, 0, 0, 24, 0, 0, 0],
            [0x07, 0x01, 0, 0, 0xe8, 0xff, 0xff, 0xff],
            [0x67, 0x07, 0, 0, 32, 0, 0, 0],
            [0x77, 0x00, 0, 0, 32, 0, 0, 0],
            [0xc7, 0x07, 0, 0, 32, 0, 0, 0],
            [0x0f, 0x27, 0, 0, 0, 0, 0, 0],
            [0x1f, 0x27, 0, 0, 0, 0, 0, 0],
            [0x1c, 0x27, 0, 0, 0, 0, 0, 0],
            [0x79, 0x18, 104, 0, 0, 0, 0, 0],
            [0x61, 0xa7, 0xb8, 0xff, 0, 0, 0, 0],
            [0x69, 0xa1, 0xb8, 0xff, 0, 0, 0, 0],
            [0x7b, 0x0a, 0xc0, 0xff, 0, 0, 0, 0],
            [0x63, 0x0a, 0xf8, 0xff, 0, 0, 0, 0],
            [0x7a, 0x0a, 0xe8, 0xff, 0, 0, 0, 0],
            [0x62, 0x0a, 0xf0, 0xff, 0, 0, 0xff, 0xff],
            [0xdb, 0x70, 8, 0, 0, 0, 0, 0],
            [0x85, 0, 0, 0, 113, 0, 0, 0],
            [0x15, 0x00, 6, 0, 0, 0, 0, 0],
            [0x25, 0x07, 5, 0, 9, 0, 0, 0],
            [0x55, 0x09, 4, 0, 0, 0, 0, 0],
            [0xd5, 0x07, 3, 0, 0, 0, 0, 0],
            [0x45, 0x01, 2, 0, 2, 0, 0, 0],
            [0x5d, 0x91, 1, 0, 0, 0, 0, 0],
            [0x05, 0, 0, 0, 0, 0, 0, 0],
            [0xb7, 0, 0, 0, 0, 0, 0, 0],
            [0x95, 0, 0, 0, 0, 0, 0, 0],
        ];
        assert_eq!(code, expected);

        let mut a = Assembler::default();
        a.load_map(R1, file.as_fd());
        let [first, second] = a.finish()[..] else {
            panic!("a map takes two instructions")
        };
        assert_eq!(
            (first.code, first.registers, first.value),
            (0x18, 0x11, file.as_raw_fd())
        );
        assert_eq!(bytes(&second), [0; 8]);
    }

    fn bytes(instruction: &Instruction) -> [u8; 8] {
        let mut bytes = [0; 8];
        bytes[0] = instruction.code;
        bytes[1] = instruction.registers;
        bytes[2..4].copy_from_slice(&instruction.offset.to_le_bytes());
        bytes[4..].copy_from_slice(&instruction.value.to_le_bytes());
        bytes
    }
}
