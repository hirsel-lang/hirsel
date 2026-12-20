use super::*;
impl Module {
    pub fn intern_pointee(&mut self, pointee: Pointee) -> PtId {
        if let Some(i) = self.pointees.iter().position(|p| *p == pointee) {
            return PtRef(i as u32);
        }
        let id = PtRef(self.pointees.len() as u32);
        self.pointees.push(pointee);
        id
    }
}
