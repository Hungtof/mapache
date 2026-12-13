pub type Rgba = [u8; 4];

pub const fn rgb(hex: u32) -> Rgba {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

pub const fn with_alpha(c: Rgba, a: u8) -> Rgba {
    [c[0], c[1], c[2], a]
}

pub const LAYERS: usize = 12;
pub mod layer {
    pub const LANDUSE: u8 = 0;
    pub const STREAM: u8 = 1;
    pub const WATER: u8 = 2;
    pub const BUILDING: u8 = 3;
    pub const OTHER: u8 = 4;
    pub const PATH: u8 = 5;
    pub const MINOR: u8 = 6;
    pub const RAIL: u8 = 7;
    pub const SECONDARY: u8 = 8;
    pub const MAJOR: u8 = 9;
    pub const CROSSING: u8 = 10;
    pub const TOP: u8 = 11;
}

pub fn layer_max_scale(layer: usize) -> f32 {
    match layer as u8 {
        layer::LANDUSE => 80.0,
        layer::STREAM => 40.0,
        layer::WATER => 400.0,
        layer::BUILDING => 15.0,
        layer::OTHER => 15.0,
        layer::PATH | layer::CROSSING => 20.0,
        layer::MINOR => 60.0,
        layer::RAIL => 200.0,
        layer::SECONDARY => 300.0,
        _ => f32::INFINITY,
    }
}

#[derive(Clone)]
pub struct Look {
    pub style: std::sync::Arc<crate::mapcss::Style>,
    pub filters: std::sync::Arc<mapache_core::filter::FilterSet>,
    pub zoom: Option<u8>,
    pub highlight_new: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { style: std::sync::Arc::new(crate::mapcss::Style::dark()), filters: Default::default(), zoom: None, highlight_new: true }
    }
}

impl Look {
    pub fn same(&self, o: &Look) -> bool {
        std::sync::Arc::ptr_eq(&self.style, &o.style) && std::sync::Arc::ptr_eq(&self.filters, &o.filters) && self.zoom == o.zoom && self.highlight_new == o.highlight_new
    }

    pub fn new_halo(&self, ds: &mapache_core::DataSet, w: mapache_core::WayIdx) -> Option<f32> {
        if !self.highlight_new || !ds.way(w).meta.is_new() {
            return None;
        }
        self.style.way_at(ds, mapache_core::Prim::Way(w), self.zoom).map(|st| halo_width(st.width))
    }
}

pub fn halo_width(line: f32) -> f32 {
    line + 5.0
}

pub fn dim(c: Rgba) -> Rgba {
    [c[0], c[1], c[2], (c[3] as u16 * 3 / 10) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{DataSet, LatLon, Meta};

    #[test]
    fn only_new_ways_have_a_halo_while_new_ones_are_highlighted() {
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.001));
        let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
        let old = ds.load_way(Meta { id: 10, ..Default::default() }, t.clone(), vec![a, b]);
        let new = ds.load_way(Meta { id: -1, ..Default::default() }, t, vec![a, b]);
        ds.finish_load();
        let mut look = Look::default();
        let line = look.style.way_at(&ds, mapache_core::Prim::Way(new), None).unwrap().width;
        assert_eq!(look.new_halo(&ds, new), Some(halo_width(line)));
        assert_eq!(look.new_halo(&ds, old), None);
        look.highlight_new = false;
        assert_eq!(look.new_halo(&ds, new), None);
    }
}
