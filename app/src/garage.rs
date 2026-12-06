//! Drivers, cars and which controller each one uses. Saved to a small text file.

use crate::race::CARS;
use eframe::egui::Color32;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct CarModel {
    pub name: String,
    pub color: Color32,
    /// File name of the car's photo inside the photos folder.
    pub photo: Option<String>,
    /// Engine power, brake and fuel tank sent to the controller this car uses.
    pub tune: Tune,
    /// Make of the real car, e.g. "Porsche".
    pub brand: String,
    /// Who the model car belongs to.
    pub owner: String,
    pub notes: String,
}

impl CarModel {
    pub fn new(name: &str, color: Color32) -> CarModel {
        CarModel { name: name.to_string(), color, photo: None, tune: Tune::default(), brand: String::new(), owner: String::new(), notes: String::new() }
    }
}

/// Tuning values for one car, each 0..=15 (as the Control Unit takes them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tune {
    pub speed: u8,
    pub brake: u8,
    pub fuel: u8,
}

impl Default for Tune {
    fn default() -> Tune {
        Tune { speed: 15, brake: 15, fuel: 15 }
    }
}

impl Tune {
    pub const BEGINNER: Tune = Tune { speed: 6, brake: 12, fuel: 15 };
    pub const CLUB: Tune = Tune { speed: 11, brake: 13, fuel: 12 };
    pub const PRO: Tune = Tune { speed: 15, brake: 15, fuel: 10 };

    fn parse(s: &str) -> Option<Tune> {
        let v: Vec<u8> = s.split(',').filter_map(|x| x.parse().ok()).collect();
        (v.len() == 3).then(|| Tune { speed: v[0].min(15), brake: v[1].min(15), fuel: v[2].min(15) })
    }

    fn to_text(self) -> String {
        format!("{},{},{}", self.speed, self.brake, self.fuel)
    }
}

#[derive(Clone, Debug)]
pub struct Garage {
    pub drivers: Vec<String>,
    /// Personal colour of each driver (same order as `drivers`; None = use the car colour).
    pub driver_colors: Vec<Option<Color32>>,
    /// Profile picture of each driver (file in the photo folder; None = no picture).
    pub driver_photos: Vec<Option<String>>,
    pub cars: Vec<CarModel>,
    /// For each controller (1..=8): chosen driver and car (index into the lists).
    pub slot_driver: [Option<usize>; CARS],
    pub slot_car: [Option<usize>; CARS],
}

impl Garage {
    pub fn sample() -> Garage {
        let drivers = ["Mia", "Leon", "Sam", "Alex", "Jona", "Lea"].iter().map(|s| s.to_string()).collect();
        let cars = vec![
            CarModel::new("Red GT", Color32::from_rgb(230, 60, 60)),
            CarModel::new("Blue Rally", Color32::from_rgb(60, 130, 240)),
            CarModel::new("Green Racer", Color32::from_rgb(60, 200, 110)),
            CarModel::new("Yellow Classic", Color32::from_rgb(250, 190, 40)),
            CarModel::new("Purple Proto", Color32::from_rgb(170, 90, 230)),
            CarModel::new("Cyan Cup", Color32::from_rgb(40, 200, 210)),
        ];
        let mut g = Garage { drivers, driver_colors: vec![None, Some(Color32::from_rgb(255, 140, 30)), None, None, None, None], cars, driver_photos: Vec::new(), slot_driver: [None; CARS], slot_car: [None; CARS] };
        for i in 0..6 {
            g.slot_driver[i] = Some(i);
            g.slot_car[i] = Some(i);
        }
        for (c, (brand, owner)) in g.cars.iter_mut().zip([("Ferrari", "Mia"), ("Subaru", "Leon"), ("Porsche", "Sam"), ("Ford", "Alex"), ("Audi", "Mia"), ("BMW", "Lea")]) {
            c.brand = brand.into();
            c.owner = owner.into();
        }
        g
    }

    pub fn driver_of(&self, slot: usize) -> Option<&str> {
        self.slot_driver[slot].and_then(|d| self.drivers.get(d)).map(|s| s.as_str())
    }

    pub fn car_of(&self, slot: usize) -> Option<&CarModel> {
        self.slot_car[slot].and_then(|c| self.cars.get(c))
    }

    pub fn remove_driver(&mut self, idx: usize) {
        self.drivers.remove(idx);
        if idx < self.driver_colors.len() {
            self.driver_colors.remove(idx);
        }
        if idx < self.driver_photos.len() {
            self.driver_photos.remove(idx);
        }
        fix_after_remove(&mut self.slot_driver, idx);
    }

    /// The personal colour of driver `idx`, if one was chosen.
    pub fn driver_color(&self, idx: usize) -> Option<Color32> {
        self.driver_colors.get(idx).copied().flatten()
    }

    pub fn set_driver_color(&mut self, idx: usize, c: Option<Color32>) {
        if self.driver_colors.len() < self.drivers.len() {
            self.driver_colors.resize(self.drivers.len(), None);
        }
        if let Some(slot) = self.driver_colors.get_mut(idx) {
            *slot = c;
        }
    }

    /// The profile picture of driver `idx`, if there is one.
    pub fn driver_photo(&self, idx: usize) -> Option<&str> {
        self.driver_photos.get(idx).and_then(|p| p.as_deref())
    }

    pub fn set_driver_photo(&mut self, idx: usize, photo: Option<String>) {
        if self.driver_photos.len() < self.drivers.len() {
            self.driver_photos.resize(self.drivers.len(), None);
        }
        if let Some(slot) = self.driver_photos.get_mut(idx) {
            *slot = photo;
        }
    }

    /// The personal colour of the driver on controller `slot`.
    pub fn slot_driver_color(&self, slot: usize) -> Option<Color32> {
        self.slot_driver[slot].and_then(|d| self.driver_color(d))
    }

    pub fn remove_car(&mut self, idx: usize) {
        self.cars.remove(idx);
        fix_after_remove(&mut self.slot_car, idx);
    }

    fn dir() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard"))
    }

    fn file() -> Option<PathBuf> {
        Some(Self::dir()?.join("garage.txt"))
    }

    /// Folder where imported car photos are kept.
    pub fn photos_dir() -> Option<PathBuf> {
        Some(Self::dir()?.join("photos"))
    }

    /// Load the saved garage, or the sample one when nothing is saved yet.
    pub fn load() -> Garage {
        let Some(path) = Self::file() else { return Garage::sample() };
        let Ok(text) = std::fs::read_to_string(path) else { return Garage::sample() };
        let mut g = Garage { drivers: vec![], driver_colors: vec![], driver_photos: vec![], cars: vec![], slot_driver: [None; CARS], slot_car: [None; CARS] };
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["driver", name] => {
                    g.drivers.push(name.to_string());
                    g.driver_colors.push(None);
                }
                ["driver", name, rgb] => {
                    let c: Vec<u8> = rgb.split(',').filter_map(|v| v.parse().ok()).collect();
                    g.drivers.push(name.to_string());
                    g.driver_colors.push((c.len() == 3).then(|| Color32::from_rgb(c[0], c[1], c[2])));
                }
                // with a profile picture (the colour may be empty)
                ["driver", name, rgb, photo] => {
                    let c: Vec<u8> = rgb.split(',').filter_map(|v| v.parse().ok()).collect();
                    g.drivers.push(name.to_string());
                    g.driver_colors.push((c.len() == 3).then(|| Color32::from_rgb(c[0], c[1], c[2])));
                    let k = g.drivers.len() - 1;
                    g.set_driver_photo(k, (!photo.is_empty()).then(|| photo.to_string()));
                }
                ["car", name, rgb, rest @ ..] => {
                    let c: Vec<u8> = rgb.split(',').filter_map(|v| v.parse().ok()).collect();
                    let color = if c.len() == 3 { Color32::from_rgb(c[0], c[1], c[2]) } else { Color32::GRAY };
                    let photo = rest.first().filter(|p| !p.is_empty()).map(|p| p.to_string());
                    let tune = rest.get(1).and_then(|t| Tune::parse(t)).unwrap_or_default();
                    let text = |k: usize| rest.get(k).map(|s| s.replace("\\n", "\n")).unwrap_or_default();
                    g.cars.push(CarModel { name: name.to_string(), color, photo, tune, brand: text(2), owner: text(3), notes: text(4) });
                }
                ["slot", i, d, c] => {
                    if let Ok(i) = i.parse::<usize>() {
                        if i < CARS {
                            g.slot_driver[i] = d.parse().ok().filter(|&d| d < g.drivers.len());
                            g.slot_car[i] = c.parse().ok().filter(|&c| c < g.cars.len());
                        }
                    }
                }
                _ => {}
            }
        }
        g
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        let mut s = String::new();
        for (k, d) in self.drivers.iter().enumerate() {
            if let Some(photo) = self.driver_photo(k) {
                let rgb = self.driver_color(k).map(|c| format!("{},{},{}", c.r(), c.g(), c.b())).unwrap_or_default();
                s.push_str(&format!("driver	{}	{}	{}
", clean(d), rgb, clean(photo)));
                continue;
            }
            match self.driver_color(k) {
                Some(c) => s.push_str(&format!("driver\t{}\t{},{},{}\n", clean(d), c.r(), c.g(), c.b())),
                None => s.push_str(&format!("driver\t{}\n", clean(d))),
            }
        }
        for c in &self.cars {
            let photo = c.photo.as_deref().unwrap_or("");
            s.push_str(&format!(
                "car\t{}\t{},{},{}\t{}\t{}\t{}\t{}\t{}\n",
                clean(&c.name),
                c.color.r(),
                c.color.g(),
                c.color.b(),
                clean(photo),
                c.tune.to_text(),
                clean(&c.brand),
                clean(&c.owner),
                // line breaks in the notes are kept as "\n"
                clean(&c.notes.replace('\n', "\\n"))
            ));
        }
        for i in 0..CARS {
            let f = |o: Option<usize>| o.map(|v| v.to_string()).unwrap_or("-".into());
            s.push_str(&format!("slot\t{}\t{}\t{}\n", i, f(self.slot_driver[i]), f(self.slot_car[i])));
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, s);
    }
}

/// Largest size a stored photo is scaled down to (keeps the app quick).
const PHOTO_MAX: (u32, u32) = (640, 400);

/// Copy a picture into `dir` as a scaled-down PNG and return its new file name.
pub fn import_photo(source: &Path, dir: &Path) -> Result<String, String> {
    import_picture(source, dir, PHOTO_MAX, "car")
}

/// Copy a picture into `dir` as a PNG no larger than `max`, named `prefix-<time>.png`.
pub fn import_picture(source: &Path, dir: &Path, max: (u32, u32), prefix: &str) -> Result<String, String> {
    let img = image::open(source).map_err(|e| format!("Could not open the picture: {e}"))?;
    let img = if img.width() > max.0 || img.height() > max.1 {
        img.resize(max.0, max.1, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create the photo folder: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = format!("{prefix}-{stamp}.png");
    img.to_rgba8().save(dir.join(&name)).map_err(|e| format!("Could not save the picture: {e}"))?;
    Ok(name)
}

/// Load a stored photo as RGBA pixels.
pub fn load_photo(dir: &Path, name: &str) -> Option<([usize; 2], Vec<u8>)> {
    let img = image::open(dir.join(name)).ok()?.to_rgba8();
    Some(([img.width() as usize, img.height() as usize], img.into_raw()))
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_scales_and_reloads() {
        let dir = std::env::temp_dir().join(format!("lapboard-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("big.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([200, 30, 30, 255])).save(&src).unwrap();
        let name = import_photo(&src, &dir.join("photos")).unwrap();
        let (size, px) = load_photo(&dir.join("photos"), &name).unwrap();
        assert!(size[0] <= 640 && size[1] <= 400);
        assert_eq!(px.len(), size[0] * size[1] * 4);
    }

    #[test]
    fn driver_colours_follow_their_driver() {
        let mut g = Garage::sample();
        let orange = Color32::from_rgb(255, 140, 30);
        assert_eq!(g.slot_driver_color(1), Some(orange), "Leon has his own colour in the sample");
        assert_eq!(g.slot_driver_color(0), None);
        // a driver added later can get one too
        g.drivers.push("Tom".into());
        g.set_driver_color(6, Some(Color32::WHITE));
        assert_eq!(g.driver_color(6), Some(Color32::WHITE));
        g.set_driver_photo(6, Some("driver-1.png".into()));
        // removing a driver keeps the others' colours in place
        g.remove_driver(0);
        assert_eq!(g.driver_photo(5), Some("driver-1.png"), "the picture moves with its driver");
        assert_eq!(g.driver_photo(0), None);
        assert_eq!(g.driver_color(0), Some(orange));
        assert_eq!(g.driver_color(5), Some(Color32::WHITE));
    }
}

fn fix_after_remove(slots: &mut [Option<usize>; CARS], idx: usize) {
    for s in slots.iter_mut() {
        *s = match *s {
            Some(v) if v == idx => None,
            Some(v) if v > idx => Some(v - 1),
            other => other,
        };
    }
}
