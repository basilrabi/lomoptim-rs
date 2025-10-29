mod block_model;

use adw::{
    Application, ApplicationWindow, ButtonContent, EntryRow, HeaderBar, PasswordEntryRow, Toast,
    ToastOverlay, ViewStack, ViewSwitcher, WindowTitle, prelude::*,
};
use block_model::BlockModel;
use gtk::{
    Box, Button, ListBox, Orientation,
    glib::{self, ExitCode, MainContext},
};
use std::{cell::RefCell, rc::Rc};

const APP_ID: &str = "org.gtk_rs.lomoptim";
const SUB_TITLE: &str = "Life of Mine Optimizer";
const TITLE: &str = "LOMOPTIM";

fn build_ui(app: &Application) {
    let block_model = Rc::new(RefCell::new(BlockModel::new()));
    let box_page_block_model = Box::builder().orientation(Orientation::Vertical).build();
    let button_db = Button::new();
    let buttoncontent_db = ButtonContent::builder()
        .icon_name("task-due-symbolic")
        .label("Initialize DB Connection")
        .build();
    let db_box = ListBox::new();
    let db_host = EntryRow::builder().title("Database Hostname").build();
    let db_name = EntryRow::builder().title("Database Name").build();
    let db_password = PasswordEntryRow::builder().title("Password").build();
    let db_schema = EntryRow::builder().title("Schema Name").build();
    let db_table = EntryRow::builder().title("Table Name").build();
    let db_user = EntryRow::builder().title("Database User").build();
    let g_box = Box::builder().orientation(Orientation::Vertical).build();
    let header_bar = HeaderBar::new();
    let switcher = ViewSwitcher::new();
    let title = WindowTitle::new(TITLE, SUB_TITLE);
    let toast_overlay = ToastOverlay::new();
    let view_stack = ViewStack::new();
    let window = ApplicationWindow::new(app);

    box_page_block_model.append(&db_box);
    box_page_block_model.append(&button_db);
    button_db.set_child(Some(&buttoncontent_db));
    db_box.append(&db_host);
    db_box.append(&db_user);
    db_box.append(&db_password);
    db_box.append(&db_name);
    db_box.append(&db_schema);
    db_box.append(&db_table);
    header_bar.pack_start(&switcher);
    header_bar.set_title_widget(Some(&title));
    g_box.append(&header_bar);
    g_box.append(&view_stack);
    switcher.set_stack(Some(&view_stack));
    toast_overlay.set_child(Some(&g_box));
    view_stack.add_titled_with_icon(
        &box_page_block_model,
        Some("page1"),
        "Block Model Database",
        "org.gnome.Boxes-symbolic",
    );
    window.set_content(Some(&toast_overlay));

    button_db.connect_clicked(glib::clone!(
        #[weak]
        buttoncontent_db,
        #[weak]
        db_host,
        #[weak]
        db_name,
        #[weak]
        db_password,
        #[weak]
        db_schema,
        #[weak]
        db_table,
        #[weak]
        db_user,
        #[weak]
        toast_overlay,
        move |_| {
            let bm_clone = Rc::clone(&block_model);
            {
                let mut bm = bm_clone.borrow_mut();
                bm.set_db_host(db_host.text().to_string());
                bm.set_db_name(db_name.text().to_string());
                bm.set_db_password(db_password.text().to_string());
                bm.set_db_schema(db_schema.text().to_string());
                bm.set_db_table(db_table.text().to_string());
                bm.set_db_user(db_user.text().to_string());
            }
            MainContext::default().spawn_local(async move {
                match bm_clone.borrow_mut().connect().await {
                    Ok(_) => {
                        toast_overlay.add_toast(Toast::new("Connection Successful"));
                        buttoncontent_db.set_icon_name("checkbox-checked-symbolic");
                    }
                    Err(e) => {
                        buttoncontent_db.set_icon_name("task-due-symbolic");
                        if let Some(source) = e.source() {
                            toast_overlay.add_toast(Toast::new(
                                format!("Connection failed: {}", source).as_str(),
                            ));
                        } else {
                            toast_overlay.add_toast(Toast::new(
                                format!("Connection failed: {}", e.to_string()).as_str(),
                            ));
                        }
                    }
                }
            });
        }
    ));

    window.present();
}

#[tokio::main]
async fn main() -> ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}
