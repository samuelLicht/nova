//! Imágenes de la pantalla: reducirlas y pasarlas a PNG.
//!
//! La captura en sí la hace el sistema (ver [`crate::winsys`]); aquí solo se
//! trabaja con los píxeles, así se puede probar en cualquier equipo.

use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset};

use crate::error::{NovaError, Result};

/// Lo más ancho o alto que se le manda al modelo de visión: suficiente para
/// leer texto normal sin llenar la memoria de la GPU.
pub const VISION_MAX_SIDE: u32 = 1600;

/// Una imagen en RGB, fila por fila de arriba abajo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    /// Título de la ventana capturada, o vacío si es la pantalla entera.
    pub title: String,
}

impl Capture {
    /// Desde los píxeles BGRA que entrega Windows.
    pub fn from_bgra(width: u32, height: u32, bgra: &[u8], title: String) -> Result<Self> {
        let pixels = (width as usize) * (height as usize);
        if width == 0 || height == 0 || bgra.len() < pixels * 4 {
            return Err(NovaError::Tool("la captura salió vacía".into()));
        }
        let mut rgb = Vec::with_capacity(pixels * 3);
        for px in bgra[..pixels * 4].as_chunks::<4>().0 {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        Ok(Self {
            width,
            height,
            rgb,
            title,
        })
    }

    /// Negra del todo: algunas apps no se dejan capturar así.
    pub fn is_blank(&self) -> bool {
        self.rgb.iter().all(|&b| b < 8)
    }

    /// Reduce la imagen para que su lado mayor no pase de `max_side`,
    /// promediando los píxeles de cada bloque.
    pub fn shrink(&self, max_side: u32) -> Capture {
        let side = self.width.max(self.height);
        if side <= max_side || max_side == 0 {
            return self.clone();
        }
        let scale = side as f64 / max_side as f64;
        let w = ((self.width as f64 / scale).round() as u32).max(1);
        let h = ((self.height as f64 / scale).round() as u32).max(1);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            let y0 = (y as f64 * scale) as u32;
            let y1 = (((y + 1) as f64 * scale) as u32).clamp(y0 + 1, self.height);
            for x in 0..w {
                let x0 = (x as f64 * scale) as u32;
                let x1 = (((x + 1) as f64 * scale) as u32).clamp(x0 + 1, self.width);
                let mut sum = [0u64; 3];
                let mut n = 0u64;
                for yy in y0..y1 {
                    let row = (yy * self.width) as usize * 3;
                    for xx in x0..x1 {
                        let i = row + xx as usize * 3;
                        sum[0] += self.rgb[i] as u64;
                        sum[1] += self.rgb[i + 1] as u64;
                        sum[2] += self.rgb[i + 2] as u64;
                        n += 1;
                    }
                }
                let n = n.max(1);
                rgb.extend_from_slice(&[
                    (sum[0] / n) as u8,
                    (sum[1] / n) as u8,
                    (sum[2] / n) as u8,
                ]);
            }
        }
        Capture {
            width: w,
            height: h,
            rgb,
            title: self.title.clone(),
        }
    }

    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| NovaError::Tool(format!("no se pudo armar la imagen: {e}")))?;
            writer
                .write_image_data(&self.rgb)
                .map_err(|e| NovaError::Tool(format!("no se pudo armar la imagen: {e}")))?;
        }
        Ok(out)
    }
}

/// Guarda la captura como `captura-2026-12-16-081500.png` en `dir`, sin
/// reemplazar ninguna que ya exista.
pub fn save(capture: &Capture, dir: &Path, now: DateTime<FixedOffset>) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)
        .map_err(|e| NovaError::Tool(format!("no se pudo crear la carpeta de capturas: {e}")))?;
    let stem = format!("captura-{}", now.format("%Y-%m-%d-%H%M%S"));
    let mut path = dir.join(format!("{stem}.png"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).png"));
        n += 1;
    }
    std::fs::write(&path, capture.to_png()?)
        .map_err(|e| NovaError::Tool(format!("no se pudo guardar la captura: {e}")))?;
    Ok(path)
}

/// Base64 estándar, para mandar la imagen a Ollama.
pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ABC[(n >> 18) as usize & 63] as char);
        out.push(ABC[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ABC[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ABC[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(width: u32, height: u32, value: u8) -> Capture {
        Capture {
            width,
            height,
            rgb: vec![value; (width * height * 3) as usize],
            title: String::new(),
        }
    }

    #[test]
    fn bgra_becomes_rgb() {
        let c = Capture::from_bgra(1, 1, &[1, 2, 3, 255], "x".into()).unwrap();
        assert_eq!(c.rgb, vec![3, 2, 1]);
        assert!(Capture::from_bgra(2, 2, &[0; 4], String::new()).is_err());
    }

    #[test]
    fn shrinks_keeping_the_shape() {
        let small = gray(3200, 1800, 100).shrink(1600);
        assert_eq!((small.width, small.height), (1600, 900));
        assert_eq!(small.rgb.len(), 1600 * 900 * 3);
        assert!(small.rgb.iter().all(|&v| v == 100));
        let same = gray(800, 600, 5).shrink(1600);
        assert_eq!((same.width, same.height), (800, 600));
    }

    #[test]
    fn blank_and_png() {
        assert!(gray(4, 4, 0).is_blank());
        assert!(!gray(4, 4, 200).is_blank());
        let png = gray(4, 4, 200).to_png().unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }

    #[test]
    fn saves_without_replacing() {
        let dir = tempfile::tempdir().unwrap();
        let now = DateTime::parse_from_rfc3339("2026-12-16T08:15:00-05:00").unwrap();
        let a = save(&gray(2, 2, 9), dir.path(), now).unwrap();
        let b = save(&gray(2, 2, 9), dir.path(), now).unwrap();
        assert!(a.ends_with("captura-2026-12-16-081500.png"));
        assert!(b.ends_with("captura-2026-12-16-081500 (2).png"));
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
