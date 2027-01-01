//! Typische Bausteine aus C64-Spielen und ihre Übersetzung für den 68000.
//!
//! Registerbelegung: d0 = A, d1 = X, d2 = Y (obere Bytes null), X-Flag = 6510-Carry.
//! a4 zeigt auf C64-Adresse 0. Adressen ab $8000 liegen darunter, deshalb erreicht `d16(a4)`
//! den gesamten C64-Speicher.

use crate::{m68k, mos6510};

pub struct Kernel {
    pub name: &'static str,
    pub c64: &'static str,
    /// Mit Programmanalyse: Zeiger und Sprungziele sind bekannt, ungenutzte Flags entfallen.
    pub optimized: &'static str,
    /// Befehl für Befehl übersetzt. d7 hält das letzte Ergebnis für N und Z.
    pub direct: &'static str,
}

impl Kernel {
    /// 68000-Takte je 6510-Takt.
    pub fn factor(&self, translation: &str) -> f64 {
        f64::from(m68k::listing(translation).bus_cycles)
            / f64::from(mos6510::listing(self.c64).cycles)
    }
}

/// Ungewichteter Mittelwert von [`Kernel::factor`] über alle Bausteine.
pub fn mean_factor(translation: impl Fn(&Kernel) -> &'static str) -> f64 {
    KERNELS
        .iter()
        .map(|k| k.factor(translation(k)))
        .sum::<f64>()
        / KERNELS.len() as f64
}

pub const KERNELS: &[Kernel] = &[
    Kernel {
        name: "Objekte bewegen",
        c64: "
schleife: lda xpos,x
          clc
          adc xvel,x
          sta xpos,x
          dex
          bpl schleife",
        optimized: "
schleife: move.b (a0,d1.w),d0
          add.b  (a1,d1.w),d0
          move.b d0,(a0,d1.w)
          subq.b #1,d1
          bpl.s  schleife",
        direct: "
schleife: lea    xpos(a4),a0
          move.b (a0,d1.w),d0
          move.b d0,d7
          sub.b  d3,d3              ; clc: X-Flag löschen
          lea    xvel(a4),a0
          move.b (a0,d1.w),d3
          addx.b d3,d0
          move.b d0,d7
          lea    xpos(a4),a0
          move.b d0,(a0,d1.w)
          move   sr,d5              ; dex lässt Carry unberührt
          subq.b #1,d1
          move.b d1,d7
          move   d5,ccr
          tst.b  d7
          bpl.s  schleife",
    },
    Kernel {
        name: "Kachelzeile zeichnen",
        c64: "
schleife: lda (z_src),y
          sta (z_dst),y
          iny
          cpy #40
          bne schleife",
        optimized: "
schleife: move.b (a0,d2.w),(a1,d2.w)
          addq.b #1,d2
          cmp.b  #40,d2
          bne.s  schleife",
        direct: "
schleife: move.b z_src+1(a4),-(sp)  ; Zeiger aus zwei Bytes zusammensetzen
          move.w (sp)+,d3
          move.b z_src(a4),d3
          lea    (a4,d3.w),a0
          move.b (a0,d2.w),d0
          move.b d0,d7
          move.b z_dst+1(a4),-(sp)
          move.w (sp)+,d3
          move.b z_dst(a4),d3
          lea    (a4,d3.w),a0
          move.b d0,(a0,d2.w)
          addq.b #1,d2
          move.b d2,d7              ; cpy setzt Carry neu
          sub.b  #40,d7
          eori   #16,ccr            ; 6510-Carry ist das Gegenteil von Borrow
          tst.b  d7
          bne.s  schleife",
    },
    Kernel {
        name: "Speicherblock kopieren",
        c64: "
schleife: lda quelle,x
          sta ziel,x
          inx
          bne schleife",
        optimized: "
schleife: move.b (a0,d1.w),(a1,d1.w)
          addq.b #1,d1
          bne.s  schleife",
        direct: "
schleife: lea    quelle(a4),a0
          move.b (a0,d1.w),d0
          move.b d0,d7
          lea    ziel(a4),a0
          move.b d0,(a0,d1.w)
          move   sr,d5
          addq.b #1,d1
          move.b d1,d7
          move   d5,ccr
          tst.b  d7
          bne.s  schleife",
    },
    Kernel {
        name: "Kollision prüfen",
        c64: "
          lda xpos,y
          sec
          sbc z_px
          bcs rechts
rechts:   cmp #16
          bcs daneben",
        optimized: "
          move.b (a0,d2.w),d0
          sub.b  z_px(a4),d0
          bcc.s  rechts
rechts:   cmp.b  #16,d0
          bcc.s  daneben",
        direct: "
          lea    xpos(a4),a0
          move.b (a0,d2.w),d0
          move.b d0,d7
          move   #16,ccr            ; sec: X-Flag setzen
          move.b z_px(a4),d3
          eori   #16,ccr
          subx.b d3,d0
          eori   #16,ccr
          move.b d0,d7
          moveq  #0,d3              ; Carry als Bedingung auswerten
          subx.b d3,d3
          bne.s  rechts
rechts:   move.b d0,d7
          sub.b  #16,d7
          eori   #16,ccr
          moveq  #0,d3
          subx.b d3,d3
          bne.s  daneben",
    },
    Kernel {
        name: "16-Bit-Addition",
        c64: "
          clc
          lda z_ptr
          adc #40
          sta z_ptr
          lda z_ptr+1
          adc #0
          sta z_ptr+1",
        optimized: "
          move.b z_ptr(a4),d0
          add.b  #40,d0
          move.b d0,z_ptr(a4)
          move.b z_ptr+1(a4),d0
          moveq  #0,d3
          addx.b d3,d0
          move.b d0,z_ptr+1(a4)",
        direct: "
          sub.b  d3,d3
          move.b z_ptr(a4),d0
          move.b d0,d7
          moveq  #40,d3
          addx.b d3,d0
          move.b d0,d7
          move.b d0,z_ptr(a4)
          move.b z_ptr+1(a4),d0
          move.b d0,d7
          moveq  #0,d3
          addx.b d3,d0
          move.b d0,d7
          move.b d0,z_ptr+1(a4)",
    },
    Kernel {
        name: "Musikroutine, eine Stimme",
        c64: "
          ldy note,x
          lda freqlo,y
          sta sidlo,x
          lda freqhi,y
          sta sidhi,x
          dec dauer,x
          bne weiter",
        optimized: "
          lea    note(a4),a0
          move.b (a0,d1.w),d2
          lea    freqlo(a4),a0
          move.b (a0,d2.w),d0
          lea    sidlo(a4),a1
          move.b d0,(a1,d1.w)
          lea    freqhi(a4),a0
          move.b (a0,d2.w),d0
          move.b d0,8(a1,d1.w)
          lea    dauer(a4),a0
          subq.b #1,(a0,d1.w)
          bne.s  weiter",
        direct: "
          lea    note(a4),a0
          move.b (a0,d1.w),d2
          move.b d2,d7
          lea    freqlo(a4),a0
          move.b (a0,d2.w),d0
          move.b d0,d7
          lea    sidlo(a4),a0
          move.b d0,(a0,d1.w)
          lea    freqhi(a4),a0
          move.b (a0,d2.w),d0
          move.b d0,d7
          lea    sidhi(a4),a0
          move.b d0,(a0,d1.w)
          lea    dauer(a4),a0
          move   sr,d5
          subq.b #1,(a0,d1.w)
          move.b (a0,d1.w),d7
          move   d5,ccr
          tst.b  d7
          bne.s  weiter",
    },
    Kernel {
        name: "Sprung über Tabelle",
        c64: "
          ldx z_state
          lda tablo,x
          sta z_vec
          lda tabhi,x
          sta z_vec+1
          jmp (z_vec)",
        optimized: "
          move.b z_state(a4),d1
          move.w d1,d3
          add.w  d3,d3
          add.w  d3,d3
          lea    ziele(pc),a0
          move.l (a0,d3.w),a0
          jmp    (a0)",
        direct: "
          move.b z_state(a4),d1
          move.b d1,d7
          lea    tablo(a4),a0
          move.b (a0,d1.w),d0
          move.b d0,d7
          move.b d0,z_vec(a4)
          lea    tabhi(a4),a0
          move.b (a0,d1.w),d0
          move.b d0,d7
          move.b d0,z_vec+1(a4)
          move   sr,d5
          moveq  #0,d3              ; 6510-Adresse in zwei Stufen nachschlagen
          move.b z_vec+1(a4),d3
          add.w  d3,d3
          add.w  d3,d3
          move.l (a3,d3.w),a0
          moveq  #0,d3
          move.b z_vec(a4),d3
          add.w  d3,d3
          add.w  d3,d3
          move.l (a0,d3.w),a0
          move   d5,ccr
          jmp    (a0)",
    },
];

/// Befehl holen und verteilen. a2 ist der 6510-Programmzähler.
const DISPATCH: &str = "
          moveq  #0,d6
          move.b (a2)+,d6
          add.w  d6,d6
          move.w (a3,d6.w),d6
          jmp    (a6,d6.w)";

/// Reiner 6510-Interpreter: C64-Befehl und zugehöriger Handler, ohne Prüfung auf Hardwarezugriffe.
const INTERPRETER: &[(&str, &str)] = &[
    (
        "lda z_ptr",
        "
          moveq  #0,d3
          move.b (a2)+,d3
          move.b (a4,d3.w),d0
          move.b d0,d7",
    ),
    (
        "sta ziel,x",
        "
          move.b (a2)+,d3
          move.b (a2)+,-(sp)
          move.w (sp)+,d4
          move.b d3,d4
          lea    (a4,d4.w),a0
          move.b d0,(a0,d1.w)",
    ),
    (
        "bne weiter",
        "
          move.b (a2)+,d3
          tst.b  d7
          beq.s  weiter             ; fällt durch
          ext.w  d3
          lea    (a2,d3.w),a2",
    ),
];

/// 68000-Takte je 6510-Takt, wenn der A500 das C64-Programm nur interpretiert.
pub fn interpreter_factor() -> f64 {
    let dispatch = m68k::listing(DISPATCH).bus_cycles;
    let factors = INTERPRETER.iter().map(|(c64, handler)| {
        f64::from(dispatch + m68k::listing(handler).bus_cycles)
            / f64::from(mos6510::listing(c64).cycles)
    });
    factors.sum::<f64>() / INTERPRETER.len() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_beats_direct_translation_in_every_kernel() {
        for kernel in KERNELS {
            let (optimized, direct) = (
                kernel.factor(kernel.optimized),
                kernel.factor(kernel.direct),
            );
            assert!(
                optimized < direct,
                "{}: {optimized:.1} >= {direct:.1}",
                kernel.name
            );
        }
    }

    #[test]
    fn interpreter_is_slower_than_any_translation() {
        assert!(interpreter_factor() > mean_factor(|k| k.direct));
    }
}
