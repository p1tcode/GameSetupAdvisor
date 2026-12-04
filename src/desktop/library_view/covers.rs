use crate::workspace::InstallationView;
use adw::prelude::*;
use gtk::{gdk, gdk_pixbuf::PixbufLoader, gio, glib};
use std::{cell::Cell, rc::Rc};

mod layout {
    use super::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Poster;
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
            if orientation == gtk::Orientation::Horizontal {
                (138, 165, -1, -1)
            } else {
                // GridView can allocate the minimum row height. Reserve the full portrait at both sizes.
                let height = if width < 0 { 207 } else { (width * 3 + 1) / 2 };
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
}
glib::wrapper! {
    pub struct PosterLayout(ObjectSubclass<layout::Poster>) @extends gtk::LayoutManager;
}

struct Thumbnail {
    bytes: glib::Bytes,
    width: i32,
    height: i32,
    stride: usize,
    format: gdk::MemoryFormat,
}

fn thumbnail_size(w: i32, h: i32) -> (i32, i32) {
    let scale = (384.0 / f64::from(w)).min(576.0 / f64::from(h)).min(1.0);
    (
        (f64::from(w) * scale).round().max(1.0) as i32,
        (f64::from(h) * scale).round().max(1.0) as i32,
    )
}

fn thumbnail(bytes: &[u8]) -> Option<Thumbnail> {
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
            let (w, h) = thumbnail_size(w, h);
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
    let (w, h) = thumbnail_size(pixels.width(), pixels.height());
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

pub(super) fn tile(game: &InstallationView) -> gtk::Box {
    let tile = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let cover = gtk::Box::new(gtk::Orientation::Vertical, 0);
    cover.set_layout_manager(Some(glib::Object::new::<PosterLayout>()));
    cover.set_overflow(gtk::Overflow::Hidden);
    cover.add_css_class("gsa-cover");
    let colors = [
        "gsa-cover-blue",
        "gsa-cover-plum",
        "gsa-cover-teal",
        "gsa-cover-ink",
    ];
    let color = game.key.bytes().fold(0u8, u8::wrapping_add);
    cover.add_css_class(colors[usize::from(color) % colors.len()]);
    let initials: String = game
        .title
        .split_whitespace()
        .filter_map(|s| s.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let monogram = gtk::Label::new(Some(&initials));
    monogram.add_css_class("gsa-cover-monogram");
    cover.append(&monogram);
    if let Some(source) = game.cover.clone() {
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.update_property(&[gtk::accessible::Property::Label(&format!(
            "Cover for {}",
            game.title
        ))]);
        picture.set_visible(false);
        cover.append(&picture);
        let cancel = gio::Cancellable::new();
        let token = cancel.clone();
        picture.connect_destroy(move |_| token.cancel());
        let weak = picture.downgrade();
        let fallback = monogram.downgrade();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                if cancel.is_cancelled() {
                    return None;
                }
                source.load(thumbnail)
            })
            .await;
            if let (Ok(Some(t)), Some(picture)) = (result, weak.upgrade()) {
                let texture =
                    gdk::MemoryTexture::new(t.width, t.height, t.format, &t.bytes, t.stride);
                picture.set_paintable(Some(&texture));
                picture.set_visible(true);
                if let Some(fallback) = fallback.upgrade() {
                    fallback.set_visible(false);
                }
            }
        });
    }
    tile.append(&cover);
    let caption = gtk::Box::new(gtk::Orientation::Vertical, 5);
    caption.add_css_class("gsa-game-caption");
    let title = crate::desktop::label(&game.title, "gsa-game-title");
    title.set_tooltip_text(Some(&game.title));
    title.set_yalign(0.0);
    title.set_lines(2);
    title.set_max_width_chars(16);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    caption.append(&title);
    caption.append(&super::launchers::tags(game));
    tile.append(&caption);
    tile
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
}
