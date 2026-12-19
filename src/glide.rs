//! A cell whose card glides to its new place and size when the layout around it changes,
//! or when the cell is told to hold the card off its own place.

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
        /// How far below its cell the card is held.
        pub shift: Cell<f32>,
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

    impl Glide {
        /// The cell's corner in the page's coordinates.
        pub fn origin(&self) -> Option<Point> {
            let obj = self.obj();
            // The clamp is the page: it holds whichever layout is shown. In the sidebar the list is.
            let page = obj.ancestor(adw::Clamp::static_type()).or_else(|| obj.ancestor(gtk::ListBox::static_type()))?;
            obj.compute_point(&page, &Point::zero())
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
            let Some(origin) = self.origin() else { return child.allocate(width, height, -1, None) };
            let to = [origin.x(), origin.y() + self.shift.get(), width as f32, height as f32];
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
            // Whole pixels: text drawn between them leaves a trail where the card has no background.
            let step = Point::new((now[0] - origin.x()).round(), (now[1] - origin.y()).round());
            let offset = gsk::Transform::new().translate(&step);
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

    /// Hold the card `dy` below the cell, gliding there; 0 lets it back.
    pub fn set_shift(&self, dy: f32) {
        let imp = self.imp();
        let old = imp.shift.replace(dy);
        if old == dy {
            return;
        }
        // A resting card stands at its cell, which may have moved unseen: a parent that only
        // changes place is not allocated again.
        let resting = !imp.armed.get() && (imp.from.get().is_none() || imp.progress.get() >= 1.0);
        if let (true, Some(origin)) = (resting, imp.origin()) {
            imp.shown.set(Some([origin.x(), origin.y() + old, self.width() as f32, self.height() as f32]));
        }
        self.glide();
    }
}
