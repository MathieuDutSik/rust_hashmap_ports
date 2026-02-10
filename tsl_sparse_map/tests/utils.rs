use std::collections::hash_map::DefaultHasher;
use std::hash::{BuildHasher, Hasher};

#[derive(Clone)]
pub struct ModBuildHasher {
    modulo: u64,
}

impl ModBuildHasher {
    pub fn new(modulo: u64) -> Self {
        Self { modulo: modulo.max(1) }
    }
}

pub struct ModHasher {
    inner: DefaultHasher,
    modulo: u64,
}

impl Hasher for ModHasher {
    fn finish(&self) -> u64 {
        self.inner.finish() % self.modulo
    }

    fn write(&mut self, bytes: &[u8]) {
        self.inner.write(bytes);
    }
}

impl BuildHasher for ModBuildHasher {
    type Hasher = ModHasher;

    fn build_hasher(&self) -> Self::Hasher {
        ModHasher {
            inner: DefaultHasher::new(),
            modulo: self.modulo,
        }
    }
}
