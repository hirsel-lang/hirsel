use super::*;

impl BodyParser {
    pub(super) fn parse_simd(&self, op: &str, result: ValueId, l: &mut Line) -> R<Inst> {
        let inst = if op == "simd" {
            let name = l.next()?;
            let op = SimdOp::ALL
                .into_iter()
                .find(|op| op.name() == name)
                .ok_or_else(|| format!("unknown vector operation `{name}`"))?;
            let first = l.value()?;
            let second = if op.binary() {
                l.expect(",")?;
                Some(l.value()?)
            } else {
                None
            };
            Inst::Simd {
                result,
                op,
                first,
                second,
                fail: l.fail()?,
            }
        } else if matches!(op, "simd_mul_add" | "simd_select" | "simd_shuffle") {
            let left = l.value()?;
            l.expect(",")?;
            let right = l.value()?;
            l.expect(",")?;
            if op == "simd_shuffle" {
                Inst::SimdShuffle {
                    result,
                    left,
                    right,
                    lanes: LaneMap::new(&l.seq("[", "]", |l| l.num())?)
                        .filter(|map| map.fits(self.types[result.index()].unwrap()))
                        .ok_or("invalid vector shuffle")?,
                }
            } else {
                let op = if op == "simd_select" {
                    SimdTernaryOp::Select
                } else {
                    SimdTernaryOp::FMulAdd
                };
                Inst::SimdTernary {
                    result,
                    op,
                    left,
                    right,
                    third: l.value()?,
                }
            }
        } else {
            let operand = l.value()?;
            l.expect(",")?;
            Inst::SimdExtract {
                result,
                operand,
                index: l.num()?,
            }
        };
        Ok(inst)
    }
}
