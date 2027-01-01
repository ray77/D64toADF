//! Befehlstabelle des 6510 einschließlich der undokumentierten Befehle.

#[rustfmt::skip]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Adc, And, Asl, Bcc, Bcs, Beq, Bit, Bmi, Bne, Bpl, Brk, Bvc, Bvs, Clc, Cld, Cli, Clv, Cmp, Cpx,
    Cpy, Dec, Dex, Dey, Eor, Inc, Inx, Iny, Jmp, Jsr, Lda, Ldx, Ldy, Lsr, Nop, Ora, Pha, Php, Pla,
    Plp, Rol, Ror, Rti, Rts, Sbc, Sec, Sed, Sei, Sta, Stx, Sty, Tax, Tay, Tsx, Txa, Txs, Tya,
    // Undokumentiert
    Alr, Anc, Ane, Arr, Dcp, Isc, Jam, Las, Lax, Lxa, Rla, Rra, Sax, Sbx, Sha, Shx, Shy, Slo, Sre,
    Tas,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Implied,
    Accumulator,
    Immediate,
    Zero,
    ZeroX,
    ZeroY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    Indirect,
    /// `(zp,x)`
    IndirectX,
    /// `(zp),y`
    IndirectY,
    Relative,
}

impl Mode {
    /// Länge des Befehls in Bytes.
    pub fn size(self) -> u16 {
        match self {
            Mode::Implied | Mode::Accumulator => 1,
            Mode::Absolute | Mode::AbsoluteX | Mode::AbsoluteY | Mode::Indirect => 3,
            _ => 2,
        }
    }
}

impl Op {
    pub fn is_branch(self) -> bool {
        use Op::*;
        matches!(self, Bcc | Bcs | Beq | Bne | Bmi | Bpl | Bvc | Bvs)
    }

    pub fn reads_carry(self) -> bool {
        use Op::*;
        matches!(self, Adc | Sbc | Rol | Ror | Bcc | Bcs | Php | Rla | Rra | Isc | Arr)
    }

    pub fn writes_carry(self) -> bool {
        use Op::*;
        matches!(
            self,
            Adc | Sbc
                | Cmp
                | Cpx
                | Cpy
                | Asl
                | Lsr
                | Rol
                | Ror
                | Clc
                | Sec
                | Plp
                | Rti
                | Slo
                | Rla
                | Sre
                | Rra
                | Dcp
                | Isc
                | Anc
                | Alr
                | Arr
                | Sbx
        )
    }

    /// Wertet N oder Z aus.
    pub fn reads_result(self) -> bool {
        matches!(self, Op::Beq | Op::Bne | Op::Bmi | Op::Bpl | Op::Php)
    }

    /// Setzt N und Z.
    pub fn writes_result(self) -> bool {
        use Op::*;
        !self.is_branch()
            && !matches!(
                self,
                Sta | Stx
                    | Sty
                    | Sax
                    | Sha
                    | Shx
                    | Shy
                    | Tas
                    | Pha
                    | Php
                    | Txs
                    | Jmp
                    | Jsr
                    | Rts
                    | Brk
                    | Jam
                    | Nop
                    | Clc
                    | Sec
                    | Cli
                    | Sei
                    | Cld
                    | Sed
                    | Clv
            )
    }
}

pub fn decode(opcode: u8) -> (Op, Mode) {
    TABLE[usize::from(opcode)]
}

#[rustfmt::skip]
const TABLE: [(Op, Mode); 256] = {
    use Op::*;
    use Mode::{
        Absolute as Abs, AbsoluteX as AbX, AbsoluteY as AbY, Accumulator as Acc, Immediate as Imm,
        Implied as Imp, Indirect as Ind, IndirectX as InX, IndirectY as InY, Relative as Rel,
        Zero as Zp, ZeroX as ZpX, ZeroY as ZpY,
    };
    [
        (Brk, Imp), (Ora, InX), (Jam, Imp), (Slo, InX), (Nop, Zp), (Ora, Zp), (Asl, Zp), (Slo, Zp),
        (Php, Imp), (Ora, Imm), (Asl, Acc), (Anc, Imm), (Nop, Abs), (Ora, Abs), (Asl, Abs), (Slo, Abs),
        (Bpl, Rel), (Ora, InY), (Jam, Imp), (Slo, InY), (Nop, ZpX), (Ora, ZpX), (Asl, ZpX), (Slo, ZpX),
        (Clc, Imp), (Ora, AbY), (Nop, Imp), (Slo, AbY), (Nop, AbX), (Ora, AbX), (Asl, AbX), (Slo, AbX),
        (Jsr, Abs), (And, InX), (Jam, Imp), (Rla, InX), (Bit, Zp), (And, Zp), (Rol, Zp), (Rla, Zp),
        (Plp, Imp), (And, Imm), (Rol, Acc), (Anc, Imm), (Bit, Abs), (And, Abs), (Rol, Abs), (Rla, Abs),
        (Bmi, Rel), (And, InY), (Jam, Imp), (Rla, InY), (Nop, ZpX), (And, ZpX), (Rol, ZpX), (Rla, ZpX),
        (Sec, Imp), (And, AbY), (Nop, Imp), (Rla, AbY), (Nop, AbX), (And, AbX), (Rol, AbX), (Rla, AbX),
        (Rti, Imp), (Eor, InX), (Jam, Imp), (Sre, InX), (Nop, Zp), (Eor, Zp), (Lsr, Zp), (Sre, Zp),
        (Pha, Imp), (Eor, Imm), (Lsr, Acc), (Alr, Imm), (Jmp, Abs), (Eor, Abs), (Lsr, Abs), (Sre, Abs),
        (Bvc, Rel), (Eor, InY), (Jam, Imp), (Sre, InY), (Nop, ZpX), (Eor, ZpX), (Lsr, ZpX), (Sre, ZpX),
        (Cli, Imp), (Eor, AbY), (Nop, Imp), (Sre, AbY), (Nop, AbX), (Eor, AbX), (Lsr, AbX), (Sre, AbX),
        (Rts, Imp), (Adc, InX), (Jam, Imp), (Rra, InX), (Nop, Zp), (Adc, Zp), (Ror, Zp), (Rra, Zp),
        (Pla, Imp), (Adc, Imm), (Ror, Acc), (Arr, Imm), (Jmp, Ind), (Adc, Abs), (Ror, Abs), (Rra, Abs),
        (Bvs, Rel), (Adc, InY), (Jam, Imp), (Rra, InY), (Nop, ZpX), (Adc, ZpX), (Ror, ZpX), (Rra, ZpX),
        (Sei, Imp), (Adc, AbY), (Nop, Imp), (Rra, AbY), (Nop, AbX), (Adc, AbX), (Ror, AbX), (Rra, AbX),
        (Nop, Imm), (Sta, InX), (Nop, Imm), (Sax, InX), (Sty, Zp), (Sta, Zp), (Stx, Zp), (Sax, Zp),
        (Dey, Imp), (Nop, Imm), (Txa, Imp), (Ane, Imm), (Sty, Abs), (Sta, Abs), (Stx, Abs), (Sax, Abs),
        (Bcc, Rel), (Sta, InY), (Jam, Imp), (Sha, InY), (Sty, ZpX), (Sta, ZpX), (Stx, ZpY), (Sax, ZpY),
        (Tya, Imp), (Sta, AbY), (Txs, Imp), (Tas, AbY), (Shy, AbX), (Sta, AbX), (Shx, AbY), (Sha, AbY),
        (Ldy, Imm), (Lda, InX), (Ldx, Imm), (Lax, InX), (Ldy, Zp), (Lda, Zp), (Ldx, Zp), (Lax, Zp),
        (Tay, Imp), (Lda, Imm), (Tax, Imp), (Lxa, Imm), (Ldy, Abs), (Lda, Abs), (Ldx, Abs), (Lax, Abs),
        (Bcs, Rel), (Lda, InY), (Jam, Imp), (Lax, InY), (Ldy, ZpX), (Lda, ZpX), (Ldx, ZpY), (Lax, ZpY),
        (Clv, Imp), (Lda, AbY), (Tsx, Imp), (Las, AbY), (Ldy, AbX), (Lda, AbX), (Ldx, AbY), (Lax, AbY),
        (Cpy, Imm), (Cmp, InX), (Nop, Imm), (Dcp, InX), (Cpy, Zp), (Cmp, Zp), (Dec, Zp), (Dcp, Zp),
        (Iny, Imp), (Cmp, Imm), (Dex, Imp), (Sbx, Imm), (Cpy, Abs), (Cmp, Abs), (Dec, Abs), (Dcp, Abs),
        (Bne, Rel), (Cmp, InY), (Jam, Imp), (Dcp, InY), (Nop, ZpX), (Cmp, ZpX), (Dec, ZpX), (Dcp, ZpX),
        (Cld, Imp), (Cmp, AbY), (Nop, Imp), (Dcp, AbY), (Nop, AbX), (Cmp, AbX), (Dec, AbX), (Dcp, AbX),
        (Cpx, Imm), (Sbc, InX), (Nop, Imm), (Isc, InX), (Cpx, Zp), (Sbc, Zp), (Inc, Zp), (Isc, Zp),
        (Inx, Imp), (Sbc, Imm), (Nop, Imp), (Sbc, Imm), (Cpx, Abs), (Sbc, Abs), (Inc, Abs), (Isc, Abs),
        (Beq, Rel), (Sbc, InY), (Jam, Imp), (Isc, InY), (Nop, ZpX), (Sbc, ZpX), (Inc, ZpX), (Isc, ZpX),
        (Sed, Imp), (Sbc, AbY), (Nop, Imp), (Isc, AbY), (Nop, AbX), (Sbc, AbX), (Inc, AbX), (Isc, AbX),
    ]
};
