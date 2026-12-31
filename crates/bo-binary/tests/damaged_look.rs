//! Damaged `.xls` and `.xlsb` files with every kind of format: read or refused, never a panic.

use bo_opc::{Limits, Package};

const XLS: [&[u8]; 2] = [
    include_bytes!("../../bo-engine/tests/fixtures/look.xls"),
    include_bytes!("../../bo-engine/tests/fixtures/chart-sheets.xls"),
];
const XLSB: [&[u8]; 4] = [
    include_bytes!("../../bo-engine/tests/fixtures/look.xlsb"),
    include_bytes!("../../bo-engine/tests/fixtures/tables.xlsb"),
    include_bytes!("../../bo-engine/tests/fixtures/pivots.xlsb"),
    include_bytes!("../../bo-engine/tests/fixtures/later.xlsb"),
];

/// A small generator of numbers, the same in every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 40).unwrap_or(0) % n
    }

    fn damage(&mut self, data: &mut [u8], from: usize) {
        if data.len() <= from {
            return;
        }
        for _ in 0..=self.below(8) {
            let at = from + self.below(data.len() - from);
            data[at] = [0, 0xFF, 0x7F, 0x80, 1, 3][self.below(6)];
        }
    }
}

#[test]
fn damaged_xls() {
    let mut rng = Rng(0x2412_2500_0001);
    let mut read = 0;
    for k in 0..3000 {
        let mut file = XLS[k % XLS.len()].to_vec();
        // The header of the container is left alone: most files open.
        rng.damage(&mut file, 512);
        read += usize::from(bo_binary::read_xls(&file).is_ok());
    }
    assert!(read > 1000, "{read}");
}

#[test]
fn damaged_xlsb() {
    let books = XLSB.map(|file| {
        let whole = Package::read(file, &Limits::default()).unwrap();
        let parts: Vec<(String, Vec<u8>)> = (whole.parts().iter())
            .filter(|p| p.name.ends_with(".bin"))
            .map(|p| (p.name.clone(), p.data.clone()))
            .collect();
        assert!(parts.len() > 4);
        (whole, parts)
    });
    let mut rng = Rng(0x2412_2500_0002);
    let mut read = 0;
    for k in 0..3000 {
        let (whole, parts) = &books[k % books.len()];
        let mut pkg = whole.clone();
        let (name, mut data) = parts[rng.below(parts.len())].clone();
        rng.damage(&mut data, 0);
        if rng.below(10) == 0 {
            data.truncate(rng.below(data.len() + 1));
        }
        pkg.put_part(&name, data);
        if let Ok(book) = bo_binary::read_xlsb_package(&pkg) {
            read += 1;
            for p in &book.pivots.parts {
                let xml = std::str::from_utf8(&p.data).unwrap();
                assert!(bo_opc::xml::well_formed(xml), "{k} {}", p.name);
            }
        }
    }
    assert!(read > 1000, "{read}");
}
