mod block_button;
mod block_model;

use adw::{
    prelude::*, Application, ApplicationWindow, ButtonContent, HeaderBar, SpinRow, ViewStack,
    ViewSwitcher, WindowTitle,
};
use block_button::BlockButton;
use block_model::BlockModel;
use gtk::{
    gio::{Cancellable, ListStore},
    glib::{self, ExitCode},
    Adjustment, Box, Button, FileDialog, FileFilter, Label, ListBox, Orientation,
};
use std::sync::{Arc, Mutex};

const APP_ID: &str = "org.gtk_rs.lomoptim";
const SUB_TITLE: &str = "Life of Mine Optimizer";
const TITLE: &str = "LoMOptim";

fn build_ui(app: &Application) {
    let block_model = Arc::new(Mutex::new(BlockModel::new()));
    let spacer_p1_file_v_pixels = 6;
    let view_stack = ViewStack::new();

    let box_p1_top = Box::builder()
        .margin_bottom(12)
        .margin_end(12)
        .margin_start(12)
        .margin_top(12)
        .orientation(Orientation::Horizontal)
        .spacing(12)
        .build();

    let spacer_p1_top_v = Box::builder().build();
    let spacer_p1_file_v1 = Box::builder()
        .margin_bottom(spacer_p1_file_v_pixels)
        .margin_top(spacer_p1_file_v_pixels)
        .orientation(Orientation::Horizontal)
        .build();
    let spacer_p1_file_v2 = Box::builder()
        .margin_bottom(spacer_p1_file_v_pixels)
        .margin_top(spacer_p1_file_v_pixels)
        .orientation(Orientation::Horizontal)
        .build();
    let spacer_p1_file_v3 = Box::builder()
        .margin_bottom(spacer_p1_file_v_pixels)
        .margin_top(spacer_p1_file_v_pixels)
        .orientation(Orientation::Horizontal)
        .build();
    let box_p1_files = Box::builder().hexpand(true).orientation(Orientation::Vertical).build();
    let button_content_block = ButtonContent::builder()
        .icon_name("document-open-symbolic")
        .label("Block CSV")
        .build();
    let button_content_collar = ButtonContent::builder()
        .icon_name("document-open-symbolic")
        .label("Collar CSV")
        .tooltip_markup(
"<b>Collar Centroid Data in CSV</b>
Accepted columns:
<tt>id</tt>\tinteger, starting at 1 in ascending order
<tt>x</tt>\tnumeric, easting
<tt>y</tt>\tnumeric, northing
<tt>z</tt>\tnumeric, elevation"
        )
        .build();
    let button_content_rock = ButtonContent::builder()
        .icon_name("document-open-symbolic")
        .label("Rock CSV")
        .tooltip_markup(
"<b>Rock Type Data in CSV</b>
Accepted columns:
<tt>name</tt>\t\t\ttext
<tt>description</tt>\ttext
<tt>density_wet</tt>\tnumeric, wet ton/m³
<tt>density_dry</tt>\tnumeric, dry ton/m³"
        )
        .build();
    let button_block = Button::builder().child(&button_content_block).build();
    let button_collar = Button::builder().child(&button_content_collar).build();
    let button_rock = Button::builder().child(&button_content_rock).build();
    let lab_files = Label::builder()
        .label("<b>File Import</b>")
        .use_markup(true)
        .build();
    let lab_file_block = Label::builder().label("Block Data CSV:").build();
    let lab_file_collar = Label::builder().label("Collar Centroids CSV:").build();
    let lab_file_rock = Label::builder().label("Rock Info CSV:").build();
    box_p1_files.append(&lab_files);
    box_p1_files.append(&spacer_p1_file_v1);
    box_p1_files.append(&lab_file_collar);
    box_p1_files.append(&button_collar);
    box_p1_files.append(&spacer_p1_file_v2);
    box_p1_files.append(&lab_file_block);
    box_p1_files.append(&button_block);
    box_p1_files.append(&spacer_p1_file_v3);
    box_p1_files.append(&lab_file_rock);
    box_p1_files.append(&button_rock);

    let adjustment_x = Adjustment::new(10.0, 0.5, 51.0, 0.5, 1.0, 1.0);
    let adjustment_y = Adjustment::new(10.0, 0.5, 51.0, 0.5, 1.0, 1.0);
    let adjustment_z = Adjustment::new(3.0, 0.5, 51.0, 0.5, 1.0, 1.0);
    let box_p1_dim = Box::builder()
        .margin_bottom(12)
        .margin_end(12)
        .margin_top(12)
        .orientation(Orientation::Vertical)
        .spacing(12)
        .build();
    let lab_dim = Label::builder()
        .label("<b>Block Size (m)</b>")
        .use_markup(true)
        .build();
    let dim_box = ListBox::new();
    let spin_row_x = SpinRow::builder()
        .adjustment(&adjustment_x)
        .digits(1)
        .numeric(true)
        .title("X")
        .subtitle("Size along x-axis")
        .build();
    let spin_row_y = SpinRow::builder()
        .adjustment(&adjustment_y)
        .digits(1)
        .numeric(true)
        .title("Y")
        .subtitle("Size along y-axis")
        .build();
    let spin_row_z = SpinRow::builder()
        .adjustment(&adjustment_z)
        .digits(1)
        .numeric(true)
        .title("Z")
        .subtitle("Size along z-axis")
        .build();
    dim_box.append(&spin_row_x);
    dim_box.append(&spin_row_y);
    dim_box.append(&spin_row_z);
    box_p1_dim.append(&lab_dim);
    box_p1_dim.append(&dim_box);

    box_p1_top.append(&box_p1_files);
    box_p1_top.append(&spacer_p1_top_v);
    box_p1_top.append(&box_p1_dim);

    let box_p1_bottom = Box::builder()
        .margin_bottom(12)
        .margin_end(12)
        .margin_start(12)
        .margin_top(12)
        .orientation(Orientation::Vertical)
        .spacing(12)
        .build();
    let button_content = ButtonContent::builder()
        .icon_name("task-due-symbolic")
        .label("Initialize Block Model")
        .build();
    let block = BlockButton::new();
    block.set_child(Some(&button_content));
    box_p1_bottom.append(&block);

    let box_p1 = Box::builder().orientation(Orientation::Vertical).build();
    box_p1.append(&box_p1_top);
    box_p1.append(&box_p1_bottom);

    view_stack.add_titled_with_icon(
        &box_p1,
        Some("p1"),
        "Block Model Data",
        "org.gnome.Boxes-symbolic",
    );

    let box_p2 = Label::new(Some("Design Parameters"));
    view_stack.add_titled_with_icon(
        &box_p2,
        Some("p2"),
        "Design Parameters",
        "org.gnome.Settings-system-symbolic",
    );

    let box_p3 = Label::new(Some("Logs"));
    view_stack.add_titled_with_icon(
        &box_p3,
        Some("p3"),
        "Logs",
        "org.gnome.SystemMonitor-symbolic",
    );

    let switcher = ViewSwitcher::new();
    switcher.set_stack(Some(&view_stack));

    let header_bar = HeaderBar::new();
    let title = WindowTitle::new(TITLE, SUB_TITLE);
    header_bar.pack_start(&switcher);
    header_bar.set_title_widget(Some(&title));

    let g_box = Box::builder().orientation(Orientation::Vertical).build();
    g_box.append(&header_bar);
    g_box.append(&view_stack);

    let window = ApplicationWindow::new(app);
    window.set_content(Some(&g_box));

    let csv_filter = FileFilter::new();
    csv_filter.set_name(Some("CSV Files"));
    csv_filter.add_mime_type("text/csv");
    let csv_filters = ListStore::new::<FileFilter>();
    csv_filters.append(&csv_filter);
    let dialog = FileDialog::builder()
        .modal(false)
        .filters(&csv_filters)
        .build();

    button_block.connect_clicked(glib::clone!(
        #[strong]
        dialog,
        #[weak]
        lab_file_block,
        #[weak]
        window,
        move |_| {
            dialog.open(
                Some(&window),
                None::<&Cancellable>,
                move |result| match result {
                    Ok(file) => {
                        if let Some(path) = file.path() {
                            lab_file_block.set_text(path.to_str().unwrap());
                        } else {
                            lab_file_block.set_text("Error selecting file");
                        }
                    }
                    Err(_) => {
                        lab_file_block.set_text("Error selecting file");
                    }
                },
            );
        }
    ));
    button_collar.connect_clicked(glib::clone!(
        #[strong]
        dialog,
        #[weak]
        lab_file_collar,
        #[weak]
        window,
        move |_| {
            dialog.open(
                Some(&window),
                None::<&Cancellable>,
                move |result| match result {
                    Ok(file) => {
                        if let Some(path) = file.path() {
                            lab_file_collar.set_text(path.to_str().unwrap());
                        } else {
                            lab_file_collar.set_text("Error selecting file");
                        }
                    }
                    Err(_) => {
                        lab_file_collar.set_text("Error selecting file");
                    }
                },
            );
        }
    ));
    button_rock.connect_clicked(glib::clone!(
        #[strong]
        dialog,
        #[weak]
        lab_file_rock,
        #[weak]
        window,
        move |_| {
            dialog.open(
                Some(&window),
                None::<&Cancellable>,
                move |result| match result {
                    Ok(file) => {
                        if let Some(path) = file.path() {
                            lab_file_rock.set_text(path.to_str().unwrap());
                        } else {
                            lab_file_rock.set_text("Error selecting file");
                        }
                    }
                    Err(_) => {
                        lab_file_rock.set_text("Error selecting file");
                    }
                },
            );
        }
    ));
    lab_file_block.connect_notify_local(
        Some("label"),
        glib::clone!(
            #[strong]
            block,
            #[strong]
            block_model,
            move |label, _| {
                let label = label.text();
                let mut bm = block_model.lock().unwrap();
                if label.len() > 4 && &label[label.len() - 4..] == ".csv" {
                    bm.set_file_block(Some(label.to_string()));
                } else {
                    bm.set_file_block(None);
                }
                block.set_sensitive(bm.with_csv());
            }
        ),
    );
    lab_file_collar.connect_notify_local(
        Some("label"),
        glib::clone!(
            #[strong]
            block,
            #[strong]
            block_model,
            move |label, _| {
                let label = label.text();
                let mut bm = block_model.lock().unwrap();
                if label.len() > 4 && &label[label.len() - 4..] == ".csv" {
                    bm.set_file_collar(Some(label.to_string()));
                } else {
                    bm.set_file_collar(None);
                }
                block.set_sensitive(bm.with_csv());
            }
        ),
    );
    lab_file_rock.connect_notify_local(
        Some("label"),
        glib::clone!(
            #[strong]
            block,
            #[strong]
            block_model,
            move |label, _| {
                let label = label.text();
                let mut bm = block_model.lock().unwrap();
                if label.len() > 4 && &label[label.len() - 4..] == ".csv" {
                    bm.set_file_rock(Some(label.to_string()));
                } else {
                    bm.set_file_rock(None);
                }
                block.set_sensitive(bm.with_csv());
            }
        ),
    );

    window.present();
}

fn main() -> ExitCode {
    let app = Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}
