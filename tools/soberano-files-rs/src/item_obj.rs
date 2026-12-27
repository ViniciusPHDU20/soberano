//! Lightweight `glib::Object` wrapper around `FileEntry` so `gio::ListStore`
//! can drive virtualized `gtk4::ListView` and `gtk4::GridView` smoothly even
//! on folders with tens of thousands of entries.

use crate::fs_model::FileEntry;
use gtk4::glib;
use gtk4::subclass::prelude::*;
use std::cell::RefCell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct FileItemObject {
        pub entry: RefCell<Option<FileEntry>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FileItemObject {
        const NAME: &'static str = "SoberanoFileItemObject";
        type Type = super::FileItemObject;
    }

    impl ObjectImpl for FileItemObject {}
}

glib::wrapper! {
    pub struct FileItemObject(ObjectSubclass<imp::FileItemObject>);
}

impl FileItemObject {
    pub fn new(entry: FileEntry) -> Self {
        let obj: Self = glib::Object::new();
        *obj.imp().entry.borrow_mut() = Some(entry);
        obj
    }

    pub fn entry(&self) -> Option<FileEntry> {
        self.imp().entry.borrow().clone()
    }
}
