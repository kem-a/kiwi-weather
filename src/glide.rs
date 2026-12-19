//! A grid cell whose card glides to its new place and size when the grid changes layout.

use adw::prelude::*;
use gtk::graphene::Point;
use gtk::{glib, gsk, subclass::prelude::*};
use std::cell::{Cell, OnceCell, RefCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Glide {
        pub child: RefCell<Option<gtk::Widget>>,
        /// Where the card was last drawn: x, y, width and height in the page's coordinates.
        pub shown: Cell<Option<[f32; 4]>>,
        /// Where the last glide started, and how far it has come (0 to 1).
        pub from: Cell<Option<[f32; 4]>>,
        pub progress: Cell<f64>,
        /// Set when the layout changes: the next allocation starts a glide.
        pub armed: Cell<bool>,
        pub anim: OnceCell<adw::TimedAnimation>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Glide {
        const NAME: &'static str = "WeatherGlide";
        type Type = super::Glide;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Glide {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            // With animations turned off, or when the cell is unmapped, libadwaita jumps
            // straight to the end value.
            let target = adw::CallbackAnimationTarget::new(glib::clone!(#[weak] obj, move |progress| {
                obj.imp().progress.set(progress);
                obj.queue_allocate();
            }));
            let anim = adw::TimedAnimation::builder()
                .widget(&*obj)
                .value_from(0.0)
                .value_to(1.0)
                .duration(300)
                .easing(adw::Easing::EaseOutCubic)
                .target(&target)
                .build();
            self.anim.set(anim).unwrap();
        }

        fn dispose(&self) {
            if let Some(child) = self.child.take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Glide {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            self.child.borrow().as_ref().map_or(gtk::SizeRequestMode::ConstantSize, |c| c.request_mode())
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            self.child.borrow().as_ref().map_or((0, 0, -1, -1), |c| c.measure(orientation, for_size))
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let Some(child) = self.child.borrow().clone() else { return };
            let obj = self.obj();
            // The clamp is the page: it holds whichever layout is shown.
            let origin = obj.ancestor(adw::Clamp::static_type()).and_then(|page| obj.compute_point(&page, &Point::zero()));
            let Some(origin) = origin else { return child.allocate(width, height, -1, None) };
            let to = [origin.x(), origin.y(), width as f32, height as f32];
            if self.armed.take() && self.shown.get().is_some() {
                self.from.set(self.shown.get());
                // A replayed animation keeps its old value until the next frame.
                self.progress.set(0.0);
                self.anim.get().unwrap().play();
            }
            let t = self.progress.get() as f32;
            let now = match self.from.get() {
                Some(from) if t < 1.0 => std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t),
                _ => to,
            };
            self.shown.set(Some(now));
            let offset = gsk::Transform::new().translate(&Point::new(now[0] - to[0], now[1] - to[1]));
            child.allocate(now[2].round() as i32, now[3].round() as i32, -1, Some(offset));
        }
    }
}

glib::wrapper! {
    pub struct Glide(ObjectSubclass<imp::Glide>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Glide {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        if let Some(old) = self.imp().child.replace(Some(child.clone().upcast())) {
            old.unparent();
        }
        child.set_parent(self);
    }

    /// Glide from where the card is now to wherever the next allocation puts this cell.
    pub fn glide(&self) {
        self.imp().armed.set(true);
        self.queue_allocate();
    }
}
