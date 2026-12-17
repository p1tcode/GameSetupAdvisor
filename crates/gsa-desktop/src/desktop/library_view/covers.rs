use crate::desktop::async_guard::RequestGate;
use adw::prelude::*;
use gsa_workspace::InstallationView;
use gtk::{gdk, gdk_pixbuf::PixbufLoader, gio, glib};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

const MAX_COVER_CACHE: usize = 240;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::desktop) enum CoverVariant {
    #[default]
    Poster,
    Banner,
}

#[derive(Clone)]
struct CachedCover<T> {
    key: String,
    variant: CoverVariant,
    source: gsa_collect::collection::artwork::CoverSource,
    texture: T,
}

pub(in crate::desktop) struct CoverCache<T = gdk::Texture> {
    entries: VecDeque<CachedCover<T>>,
}

impl<T> Default for CoverCache<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }
}

impl<T: Clone> CoverCache<T> {
    #[cfg(test)]
    pub fn get(
        &mut self,
        key: &str,
        source: &gsa_collect::collection::artwork::CoverSource,
    ) -> Option<T> {
        self.get_variant(key, CoverVariant::Poster, source)
    }

    pub fn get_variant(
        &mut self,
        key: &str,
        variant: CoverVariant,
        source: &gsa_collect::collection::artwork::CoverSource,
    ) -> Option<T> {
        let pos = self.entries.iter().position(|entry| {
            entry.key == key && entry.variant == variant && &entry.source == source
        })?;
        let entry = self.entries.remove(pos)?;
        let tex = entry.texture.clone();
        self.entries.push_back(entry);
        Some(tex)
    }

    #[cfg(test)]
    pub fn insert(
        &mut self,
        key: String,
        source: gsa_collect::collection::artwork::CoverSource,
        texture: T,
    ) {
        self.insert_variant(key, CoverVariant::Poster, source, texture);
    }

    pub fn insert_variant(
        &mut self,
        key: String,
        variant: CoverVariant,
        source: gsa_collect::collection::artwork::CoverSource,
        texture: T,
    ) {
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.key == key && e.variant == variant)
        {
            self.entries.remove(pos);
        }
        while self.entries.len() >= MAX_COVER_CACHE {
            self.entries.pop_front();
        }
        self.entries.push_back(CachedCover {
            key,
            variant,
            source,
            texture,
        });
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

mod layout {
    use super::*;
    use gtk::subclass::prelude::*;

    pub struct Poster {
        pub min_width: Cell<i32>,
        pub nat_width: Cell<i32>,
    }
    impl Default for Poster {
        fn default() -> Self {
            Self {
                min_width: Cell::new(138),
                nat_width: Cell::new(165),
            }
        }
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Poster {
        const NAME: &'static str = "GsaPosterLayout";
        type Type = super::PosterLayout;
        type ParentType = gtk::LayoutManager;
    }
    impl ObjectImpl for Poster {}
    impl LayoutManagerImpl for Poster {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(
            &self,
            _: &gtk::Widget,
            orientation: gtk::Orientation,
            width: i32,
        ) -> (i32, i32, i32, i32) {
            let min_w = self.min_width.get();
            let nat_w = self.nat_width.get();
            if orientation == gtk::Orientation::Horizontal {
                (min_w, nat_w, -1, -1)
            } else {
                // GridView can allocate the minimum row height. Reserve the full portrait at both sizes.
                let height = if width < 0 {
                    (min_w * 3 + 1) / 2
                } else {
                    (width * 3 + 1) / 2
                };
                (height, height, -1, -1)
            }
        }
        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _: i32) {
            let mut child = widget.first_child();
            while let Some(layer) = child {
                if layer.should_layout() {
                    layer.allocate(width, height, -1, None);
                }
                child = layer.next_sibling();
            }
        }
    }

    /// Fixed-size compact cover thumbnail layout for the workspace left navigation rail.
    /// Locks both minimum and natural size so high-res Steam/Heroic cover textures never expand the rail.
    pub struct CompactCover {
        pub width: Cell<i32>,
        pub height: Cell<i32>,
    }
    impl Default for CompactCover {
        fn default() -> Self {
            Self {
                width: Cell::new(46),
                height: Cell::new(62),
            }
        }
    }
    #[glib::object_subclass]
    impl ObjectSubclass for CompactCover {
        const NAME: &'static str = "GsaCompactCoverLayout";
        type Type = super::CompactCoverLayout;
        type ParentType = gtk::LayoutManager;
    }
    impl ObjectImpl for CompactCover {}
    impl LayoutManagerImpl for CompactCover {
        fn measure(
            &self,
            _: &gtk::Widget,
            orientation: gtk::Orientation,
            _: i32,
        ) -> (i32, i32, i32, i32) {
            let size = if orientation == gtk::Orientation::Horizontal {
                self.width.get()
            } else {
                self.height.get()
            };
            (size, size, -1, -1)
        }
        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _: i32) {
            let mut child = widget.first_child();
            while let Some(layer) = child {
                if layer.should_layout() {
                    layer.allocate(width, height, -1, None);
                }
                child = layer.next_sibling();
            }
        }
    }
}
glib::wrapper! {
    pub struct PosterLayout(ObjectSubclass<layout::Poster>) @extends gtk::LayoutManager;
}
impl PosterLayout {
    fn with_widths(min_width: i32, nat_width: i32) -> Self {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let obj: Self = glib::Object::new();
        obj.imp().min_width.set(min_width);
        obj.imp().nat_width.set(nat_width);
        obj
    }
}
glib::wrapper! {
    pub struct CompactCoverLayout(ObjectSubclass<layout::CompactCover>) @extends gtk::LayoutManager;
}
impl CompactCoverLayout {
    fn new(width: i32, height: i32) -> Self {
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        let obj: Self = glib::Object::new();
        obj.imp().width.set(width);
        obj.imp().height.set(height);
        obj
    }
}

struct Thumbnail {
    bytes: glib::Bytes,
    width: i32,
    height: i32,
    stride: usize,
    format: gdk::MemoryFormat,
}

fn thumbnail_size(w: i32, h: i32) -> (i32, i32) {
    thumbnail_size_bounded(w, h, 384.0, 576.0)
}

fn thumbnail_banner_size(w: i32, h: i32) -> (i32, i32) {
    thumbnail_size_bounded(w, h, 320.0, 240.0)
}

fn thumbnail_size_bounded(w: i32, h: i32, max_w: f64, max_h: f64) -> (i32, i32) {
    let scale = (max_w / f64::from(w)).min(max_h / f64::from(h)).min(1.0);
    (
        (f64::from(w) * scale).round().max(1.0) as i32,
        (f64::from(h) * scale).round().max(1.0) as i32,
    )
}

fn thumbnail(bytes: &[u8]) -> Option<Thumbnail> {
    decode_thumbnail(bytes, thumbnail_size)
}

fn thumbnail_banner(bytes: &[u8]) -> Option<Thumbnail> {
    decode_thumbnail(bytes, thumbnail_banner_size)
}

fn decode_thumbnail(bytes: &[u8], sizer: fn(i32, i32) -> (i32, i32)) -> Option<Thumbnail> {
    let format = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return None;
    };
    let loader = PixbufLoader::with_type(format).ok()?;
    let valid = Rc::new(Cell::new(false));
    let dimensions = valid.clone();
    loader.connect_size_prepared(move |loader, w, h| {
        if w > 0 && h > 0 && w <= 8192 && h <= 8192 && i64::from(w) * i64::from(h) <= 24_000_000 {
            dimensions.set(true);
            let (w, h) = sizer(w, h);
            loader.set_size(w, h);
        } else {
            loader.set_size(1, 1);
        }
    });
    let result = loader.write(bytes);
    loader.close().ok()?;
    result.ok()?;
    if !valid.get() {
        return None;
    }
    let mut pixels = loader.pixbuf()?;
    let (w, h) = sizer(pixels.width(), pixels.height());
    if (pixels.width(), pixels.height()) != (w, h) {
        pixels = pixels.scale_simple(w, h, gtk::gdk_pixbuf::InterpType::Bilinear)?;
    }
    Some(Thumbnail {
        width: pixels.width(),
        height: pixels.height(),
        stride: pixels.rowstride() as usize,
        bytes: pixels.read_pixel_bytes(),
        format: if pixels.has_alpha() {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        },
    })
}

const COVER_COLORS: [&str; 4] = [
    "gsa-cover-blue",
    "gsa-cover-plum",
    "gsa-cover-teal",
    "gsa-cover-ink",
];

pub(in crate::desktop) struct CoverSlot {
    pub box_: gtk::Box,
    monogram: gtk::Label,
    picture: gtk::Picture,
    variant: CoverVariant,
    bound_key: Rc<RefCell<Option<String>>>,
    cancel: Rc<RefCell<Option<gio::Cancellable>>>,
    gate: RequestGate,
}

impl CoverSlot {
    pub fn new() -> Self {
        Self::new_poster(138, 165, false)
    }

    pub fn new_poster_compact() -> Self {
        Self::new_poster(104, 126, true)
    }

    fn new_poster(min_w: i32, nat_w: i32, compact: bool) -> Self {
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
        box_.set_layout_manager(Some(PosterLayout::with_widths(min_w, nat_w)));
        box_.set_overflow(gtk::Overflow::Hidden);
        box_.add_css_class("gsa-cover");
        if compact {
            box_.add_css_class("gsa-cover-compact");
        }

        let monogram = gtk::Label::new(None);
        monogram.add_css_class("gsa-cover-monogram");
        if compact {
            monogram.add_css_class("gsa-cover-monogram-compact");
        }
        box_.append(&monogram);

        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_visible(false);
        box_.append(&picture);

        Self {
            box_,
            monogram,
            picture,
            variant: CoverVariant::Poster,
            bound_key: Rc::new(RefCell::new(None)),
            cancel: Rc::new(RefCell::new(None)),
            gate: RequestGate::new(),
        }
    }

    pub fn new_banner(width: i32, height: i32) -> Self {
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
        box_.set_layout_manager(Some(CompactCoverLayout::new(width, height)));
        box_.set_hexpand(false);
        box_.set_vexpand(false);
        box_.set_halign(gtk::Align::Start);
        box_.set_valign(gtk::Align::Center);
        box_.set_overflow(gtk::Overflow::Hidden);
        box_.add_css_class("gsa-cover");
        box_.add_css_class("gsa-list-banner");

        let monogram = gtk::Label::new(None);
        monogram.add_css_class("gsa-cover-monogram");
        monogram.add_css_class("gsa-list-banner-monogram");
        monogram.set_halign(gtk::Align::Center);
        monogram.set_valign(gtk::Align::Center);
        box_.append(&monogram);

        let picture = gtk::Picture::new();
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_visible(false);
        box_.append(&picture);

        Self {
            box_,
            monogram,
            picture,
            variant: CoverVariant::Banner,
            bound_key: Rc::new(RefCell::new(None)),
            cancel: Rc::new(RefCell::new(None)),
            gate: RequestGate::new(),
        }
    }

    pub fn new_compact(width: i32, height: i32) -> Self {
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
        box_.set_layout_manager(Some(CompactCoverLayout::new(width, height)));
        box_.set_hexpand(false);
        box_.set_vexpand(false);
        box_.set_halign(gtk::Align::Start);
        box_.set_valign(gtk::Align::Center);
        box_.set_overflow(gtk::Overflow::Hidden);
        box_.add_css_class("gsa-cover");
        box_.add_css_class("gsa-rail-cover");

        let monogram = gtk::Label::new(None);
        monogram.add_css_class("gsa-cover-monogram");
        monogram.add_css_class("gsa-rail-cover-monogram");
        monogram.set_halign(gtk::Align::Center);
        monogram.set_valign(gtk::Align::Center);
        box_.append(&monogram);

        let picture = gtk::Picture::new();
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_visible(false);
        box_.append(&picture);

        Self {
            box_,
            monogram,
            picture,
            variant: CoverVariant::Poster,
            bound_key: Rc::new(RefCell::new(None)),
            cancel: Rc::new(RefCell::new(None)),
            gate: RequestGate::new(),
        }
    }

    pub fn unbind(&self) {
        self.gate.invalidate();
        if let Some(c) = self.cancel.borrow_mut().take() {
            c.cancel();
        }
        self.bound_key.borrow_mut().take();
        self.picture.set_paintable(gtk::gdk::Paintable::NONE);
        self.picture.set_visible(false);
        self.monogram.set_visible(true);
    }

    pub fn bind(&self, game: &InstallationView, cache: &Rc<RefCell<CoverCache>>) {
        let token = self.gate.issue();
        if let Some(c) = self.cancel.borrow_mut().take() {
            c.cancel();
        }
        *self.bound_key.borrow_mut() = Some(game.key.clone());

        let color_idx =
            usize::from(game.key.bytes().fold(0u8, u8::wrapping_add)) % COVER_COLORS.len();
        for (idx, cls) in COVER_COLORS.iter().enumerate() {
            if idx == color_idx {
                self.box_.add_css_class(cls);
            } else {
                self.box_.remove_css_class(cls);
            }
        }

        let initials: String = game
            .title
            .split_whitespace()
            .filter_map(|s| s.chars().find(|c| c.is_alphanumeric()))
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        self.monogram.set_label(&initials);
        self.picture
            .update_property(&[gtk::accessible::Property::Label(&format!(
                "Cover for {}",
                game.title
            ))]);

        let Some(source) = game.cover.clone() else {
            self.picture.set_paintable(gtk::gdk::Paintable::NONE);
            self.picture.set_visible(false);
            self.monogram.set_visible(true);
            return;
        };

        let variant = self.variant;
        if let Some(cached) = cache.borrow_mut().get_variant(&game.key, variant, &source) {
            self.picture.set_paintable(Some(&cached));
            self.picture.set_visible(true);
            self.monogram.set_visible(false);
            return;
        }

        self.picture.set_paintable(gtk::gdk::Paintable::NONE);
        self.picture.set_visible(false);
        self.monogram.set_visible(true);

        let cancel = gio::Cancellable::new();
        *self.cancel.borrow_mut() = Some(cancel.clone());
        let expected_key = game.key.clone();
        let bound_key = self.bound_key.clone();
        let gate = self.gate.clone();
        let weak_pic = self.picture.downgrade();
        let weak_mono = self.monogram.downgrade();
        let cache_rc = Rc::downgrade(cache);
        let src_for_cache = source.clone();

        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                if cancel.is_cancelled() {
                    return None;
                }
                match variant {
                    CoverVariant::Poster => source.load(thumbnail),
                    CoverVariant::Banner => source.load_banner(thumbnail_banner),
                }
            })
            .await;
            let Ok(Some(t)) = result else {
                return;
            };
            let texture: gdk::Texture =
                gdk::MemoryTexture::new(t.width, t.height, t.format, &t.bytes, t.stride).upcast();
            if let Some(cache) = cache_rc.upgrade() {
                cache.borrow_mut().insert_variant(
                    expected_key.clone(),
                    variant,
                    src_for_cache,
                    texture.clone(),
                );
            }
            if !gate.is_current(token)
                || bound_key.borrow().as_deref() != Some(expected_key.as_str())
            {
                return;
            }
            if let Some(picture) = weak_pic.upgrade() {
                picture.set_paintable(Some(&texture));
                picture.set_visible(true);
                if let Some(fallback) = weak_mono.upgrade() {
                    fallback.set_visible(false);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};

    #[test]
    fn decodes_a_small_portrait_and_rejects_unusable_images() {
        let portrait = Pixbuf::new(Colorspace::Rgb, false, 8, 600, 900).unwrap();
        portrait.fill(0x142438ff);
        for format in ["jpeg", "png"] {
            let encoded = portrait.save_to_bufferv(format, &[]).unwrap();
            let data = thumbnail(&encoded).unwrap();
            assert_eq!((data.width, data.height), (384, 576));
            assert!(data.bytes.len() <= 384 * 576 * 4);
        }
        assert!(thumbnail(b"\x89PNG\r\n\x1a\nbroken").is_none());
        assert!(thumbnail(b"<svg/>").is_none());
        let oversized = Pixbuf::new(Colorspace::Rgb, false, 8, 9000, 1).unwrap();
        oversized.fill(0);
        assert!(thumbnail(&oversized.save_to_bufferv("png", &[]).unwrap()).is_none());
    }

    #[test]
    fn cover_cache_enforces_lru_bound() {
        let mut cache = CoverCache::<usize>::default();
        let temp = tempfile::tempdir().unwrap();
        let game = gsa_collect::collection::Game {
            key: "steam-native-100-0123456789ab".into(),
            title: "Test".into(),
            instance: gsa_collect::collection::Instance {
                id: "steam-native".into(),
                launcher: gsa_collect::collection::Launcher::Steam,
                installation: gsa_collect::collection::InstallationKind::Native,
                policy: gsa_collect::collection::IntegrationPolicy::Enabled,
                detected: true,
                format: "steam-vdf".into(),
            },
            installation: temp.path().to_path_buf(),
            launcher_root: temp.path().to_path_buf(),
            config_root: temp.path().to_path_buf(),
            index: temp.path().to_path_buf(),
            local_id: "100".into(),
            executable: None,
            build: None,
            support_tool: false,
            library_index: None,
        };
        let src = gsa_collect::collection::artwork::CoverSource::for_game(&game).unwrap();
        for i in 0..(MAX_COVER_CACHE + 25) {
            cache.insert(format!("key-{i}"), src.clone(), i);
        }
        assert_eq!(cache.len(), MAX_COVER_CACHE);
        assert!(cache.get("key-0", &src).is_none());
        assert_eq!(
            cache.get(&format!("key-{}", MAX_COVER_CACHE + 24), &src),
            Some(MAX_COVER_CACHE + 24)
        );

        // Poster and Banner variants share the same game key without colliding.
        cache.insert_variant("same-game".into(), CoverVariant::Poster, src.clone(), 1);
        cache.insert_variant("same-game".into(), CoverVariant::Banner, src.clone(), 2);
        assert_eq!(
            cache.get_variant("same-game", CoverVariant::Poster, &src),
            Some(1)
        );
        assert_eq!(
            cache.get_variant("same-game", CoverVariant::Banner, &src),
            Some(2)
        );

        let banner = Pixbuf::new(Colorspace::Rgb, false, 8, 460, 215).unwrap();
        banner.fill(0x223344ff);
        let encoded = banner.save_to_bufferv("jpeg", &[]).unwrap();
        let thumb = thumbnail_banner(&encoded).unwrap();
        assert_eq!((thumb.width, thumb.height), (320, 150));
    }
}
