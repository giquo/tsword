//! Cifrado Sapphire II, el que usa SWORD para los módulos con `CipherKey`.
//! Algunos módulos libres vienen cifrados con la clave publicada en su
//! `.conf`; los de pago traen la clave vacía y no se pueden leer.
//!
//! SWORD descifra cada bloque comprimido (o cada entrada, en módulos sin
//! comprimir) partiendo del estado recién inicializado con la clave.

#[derive(Clone)]
pub struct Sapphire {
    cards: [u8; 256],
    rotor: u8,
    ratchet: u8,
    avalanche: u8,
    last_plain: u8,
    last_cipher: u8,
}

impl Sapphire {
    pub fn new(key: &[u8]) -> Sapphire {
        let mut s = Sapphire {
            cards: std::array::from_fn(|i| i as u8),
            rotor: 0,
            ratchet: 0,
            avalanche: 0,
            last_plain: 0,
            last_cipher: 0,
        };
        if key.is_empty() {
            return s;
        }
        let mut rsum: u8 = 0;
        let mut keypos = 0usize;
        for i in (1..=255u8).rev() {
            let to_swap = s.keyrand(i, key, &mut rsum, &mut keypos);
            s.cards.swap(i as usize, to_swap as usize);
        }
        s.rotor = s.cards[1];
        s.ratchet = s.cards[3];
        s.avalanche = s.cards[5];
        s.last_plain = s.cards[7];
        s.last_cipher = s.cards[rsum as usize];
        s
    }

    fn keyrand(&self, limit: u8, key: &[u8], rsum: &mut u8, keypos: &mut usize) -> u8 {
        let mut mask: u32 = 1;
        while mask < limit as u32 {
            mask = (mask << 1) + 1;
        }
        let mut retry = 0;
        loop {
            *rsum = self.cards[*rsum as usize].wrapping_add(key[*keypos]);
            *keypos += 1;
            if *keypos >= key.len() {
                *keypos = 0;
                *rsum = rsum.wrapping_add(key.len() as u8);
            }
            let mut u = (mask & *rsum as u32) as u8;
            retry += 1;
            if retry > 11 {
                u %= limit;
            }
            if u <= limit {
                return u;
            }
        }
    }

    pub fn decrypt_byte(&mut self, b: u8) -> u8 {
        let c = &mut self.cards;
        self.ratchet = self.ratchet.wrapping_add(c[self.rotor as usize]);
        self.rotor = self.rotor.wrapping_add(1);
        let swap = c[self.last_cipher as usize];
        c[self.last_cipher as usize] = c[self.ratchet as usize];
        c[self.ratchet as usize] = c[self.last_plain as usize];
        c[self.last_plain as usize] = c[self.rotor as usize];
        c[self.rotor as usize] = swap;
        self.avalanche = self.avalanche.wrapping_add(c[swap as usize]);
        let a = c[(c[self.ratchet as usize].wrapping_add(c[self.rotor as usize])) as usize];
        let inner = c[self.last_plain as usize]
            .wrapping_add(c[self.last_cipher as usize])
            .wrapping_add(c[self.avalanche as usize]);
        let bb = c[c[inner as usize] as usize];
        self.last_plain = b ^ a ^ bb;
        self.last_cipher = b;
        self.last_plain
    }

    /// Descifra `data` con una copia del estado inicial.
    pub fn decrypt(&self, data: &mut [u8]) {
        let mut work = self.clone();
        for b in data {
            *b = work.decrypt_byte(*b);
        }
    }
}
