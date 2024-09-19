use gtk::{
    self,
    glib::{
        self,
        Object,
    },
    prelude::*,
    subclass::prelude::*,
};

#[derive(Default)]
pub struct BlockButtonPrivate;

#[glib::object_subclass]
impl ObjectSubclass for BlockButtonPrivate {
    const NAME: &'static str = "LomoptimBlockButton";
    type Type = super::BlockButton;
    type ParentType = gtk::Button;
}

impl ObjectImpl for BlockButtonPrivate {
    fn constructed(&self) {
        self.parent_constructed();
        self.obj().set_sensitive(false);
    }
}

impl WidgetImpl for BlockButtonPrivate {}

impl ButtonImpl for BlockButtonPrivate {}

glib::wrapper! {
    pub struct BlockButton(ObjectSubclass<BlockButtonPrivate>)
        @extends gtk::Button, gtk::Widget,
        @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
}

impl BlockButton {
    pub fn new() -> Self {
        Object::builder().build()
    }
}


