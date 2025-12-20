mod block_model;
mod dinic;
mod utils;

use adw::{
    Application, ApplicationWindow, ButtonContent, EntryRow, HeaderBar, PasswordEntryRow, SpinRow,
    Spinner, Toast, ToastOverlay, ViewStack, ViewSwitcher, WindowTitle, prelude::*,
};
use block_model::{BlockModel, Config, export_lom, export_schedule, get_maxflow, schedule_greedy};
use gtk::{
    Adjustment, Box, Button, IconTheme, Label, ListBox, Orientation,
    gdk::Display,
    gio::{Resource, resources_register},
    glib::{self, ExitCode, MainContext},
};
use serde_json::from_str;
use std::{
    fs::read_to_string,
    sync::{Arc, Mutex},
};

const APP_ID: &str = "org.gtk_rs.lomoptim";
const SUB_TITLE: &str = "Life of Mine Optimizer";
const TITLE: &str = "LOMOPTIM";

fn build_ui(app: &Application) {
    let adj_inventory_lim_dmt =
        Adjustment::new(5000000.0, 0.0, 10000000.0, 100000.0, 1000000.0, 0.0);
    let adj_inventory_lim_ni = Adjustment::new(1.0, 0.5, 1.5, 0.01, 0.1, 0.0);
    let adj_max_mining = Adjustment::new(12000000.0, 0.0, 15000000.0, 500000.0, 500000.0, 0.0);
    let adj_max_production = Adjustment::new(11000000.0, 0.0, 15000000.0, 500000.0, 500000.0, 0.0);
    let adj_moisture_lim = Adjustment::new(36.0, 30.0, 40.0, 0.01, 0.01, 0.0);
    let adj_moisture_sap = Adjustment::new(33.0, 25.0, 36.0, 0.01, 0.01, 0.0);
    let adj_recovery_sap = Adjustment::new(0.95, 0.5, 1.0, 0.0001, 0.0001, 0.0);
    let adj_sales_lim = Adjustment::new(6000000.0, 0.0, 11000000.0, 100000.0, 100000.0, 0.0);
    let adj_sales_sap = Adjustment::new(4000000.0, 0.0, 11000000.0, 50000.0, 50000.0, 0.0);
    let block_model = Arc::new(Mutex::new(BlockModel::new()));
    let block_model_clone_a = Arc::clone(&block_model);
    let block_model_clone_b = Arc::clone(&block_model);
    let block_model_clone_c = Arc::clone(&block_model);
    let block_model_clone_d = Arc::clone(&block_model);
    let block_model_clone_e = Arc::clone(&block_model);
    let block_model_clone_f = Arc::clone(&block_model);
    let box_page_block_model = Box::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    let box_page_block_model_parameters = Box::builder()
        .orientation(Orientation::Horizontal)
        .hexpand(true)
        .vexpand(true)
        .spacing(12)
        .build();
    let box_page_simulated_annealing = Box::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    let box_page_simulated_annealing_parameters = Box::builder()
        .orientation(Orientation::Horizontal)
        .hexpand(true)
        .vexpand(true)
        .spacing(12)
        .build();
    let button_bm = Button::new();
    let button_bm_sa = Button::new();
    let button_db = Button::new();
    let button_ex = Button::new();
    let button_ex_sa = Button::new();
    let button_gd = Button::new();
    let button_sa = Button::new();
    let buttoncontent_bm = ButtonContent::builder()
        .icon_name("task")
        .label("Initialize Block Model")
        .build();
    let buttoncontent_bm_sa = ButtonContent::builder()
        .icon_name("task")
        .label("Initialize LOM for Annual Slice")
        .build();
    let buttoncontent_db = ButtonContent::builder()
        .icon_name("task")
        .label("Initialize DB Connection")
        .build();
    let buttoncontent_ex = ButtonContent::builder()
        .icon_name("task")
        .label("Export Mineable Blocks")
        .build();
    let buttoncontent_ex_sa = ButtonContent::builder()
        .icon_name("task")
        .label("Export Scheduled Blocks")
        .build();
    let buttoncontent_gd = ButtonContent::builder()
        .icon_name("task")
        .label("Schedule Blocks Greedily")
        .build();
    let buttoncontent_sa = ButtonContent::builder()
        .icon_name("task")
        .label("Perform Simulated Annealing")
        .build();
    let db_box = ListBox::new();
    let db_host = EntryRow::builder().title("Database Hostname").build();
    let db_name = EntryRow::builder().title("Database Name").build();
    let db_ore_lim = EntryRow::builder()
        .title("Limonite Ore Field")
        .tooltip_text("Boolean expression: will the limonite be handled as ore?")
        .build();
    let db_ore_sap = EntryRow::builder()
        .title("Saprolite Ore Field")
        .tooltip_text("Boolean expression: will the saprolite be handled as ore?")
        .build();
    let db_password = PasswordEntryRow::builder().title("Password").build();
    let db_postfix = EntryRow::builder()
        .title("Postfix of Exported Table")
        .build();
    let db_rank = EntryRow::builder()
        .title("Mining Rank Field")
        .tooltip_text("Integer expression: ordinality of excavation")
        .build();
    let db_recovery_lim = EntryRow::builder()
        .title("Limonite Recovery Field")
        .tooltip_text("Float8 expression: saleable portion of limonite")
        .build();
    let db_remaining = EntryRow::builder()
        .title("Block Remaining Field")
        .tooltip_text("Float8 expression: fraction of block not yet excavated")
        .build();
    let db_schema = EntryRow::builder().title("Schema Name").build();
    let db_table = EntryRow::builder().title("Table Name").build();
    let db_user = EntryRow::builder().title("Database User").build();
    let db_value_lim = EntryRow::builder()
        .title("Limonite Value Field")
        .tooltip_text("Float8 expression: estimated value of limonite portion in PhP")
        .build();
    let db_value_rck = EntryRow::builder()
        .title("Rock Value Field")
        .tooltip_text("Float8 expression: estimated value of rock portion in PhP.")
        .build();
    let db_value_sap = EntryRow::builder()
        .title("Saprolite Value Field")
        .tooltip_text("Float8 expression: estimated value of saprolite portion in PhP")
        .build();
    let display = Display::default().unwrap();
    let field_box = ListBox::new();
    let g_box = Box::builder().orientation(Orientation::Vertical).build();
    let header_bar = HeaderBar::new();
    let sa_box_l = ListBox::new();
    let sa_box_r = ListBox::new();
    let sa_inventory_lim_dmt = SpinRow::builder()
        .adjustment(&adj_inventory_lim_dmt)
        .climb_rate(100000.0)
        .digits(0)
        .numeric(true)
        .subtitle("Declared inventory in DMT")
        .title("Limonite Unrecognized Pile")
        .build();
    let sa_inventory_lim_ni = SpinRow::builder()
        .adjustment(&adj_inventory_lim_ni)
        .climb_rate(0.01)
        .digits(2)
        .numeric(true)
        .subtitle("Estimated Ni Content in %")
        .title("Limonite Unrecognized Pile")
        .build();
    let sa_max_mining = SpinRow::builder()
        .adjustment(&adj_max_mining)
        .climb_rate(100000.0)
        .digits(0)
        .numeric(true)
        .subtitle("ECC condition in WMT")
        .title("Extraction Limit")
        .build();
    let sa_max_production = SpinRow::builder()
        .adjustment(&adj_max_production)
        .climb_rate(100000.0)
        .digits(0)
        .numeric(true)
        .subtitle("ECC condition in WMT")
        .title("Production Limit")
        .build();
    let sa_moisture_lim = SpinRow::builder()
        .adjustment(&adj_moisture_lim)
        .climb_rate(0.01)
        .digits(2)
        .numeric(true)
        .subtitle("Content in %")
        .title("Limonite Moisture")
        .build();
    let sa_moisture_sap = SpinRow::builder()
        .adjustment(&adj_moisture_sap)
        .climb_rate(0.01)
        .digits(2)
        .numeric(true)
        .subtitle("Content in %")
        .title("Saprolite Moisture")
        .build();
    let sa_recovery_sap = SpinRow::builder()
        .adjustment(&adj_recovery_sap)
        .climb_rate(0.01)
        .digits(4)
        .numeric(true)
        .subtitle("Saleable portion")
        .title("Saprolite Recovery")
        .build();
    let sa_sales_lim = SpinRow::builder()
        .adjustment(&adj_sales_lim)
        .climb_rate(100000.0)
        .digits(0)
        .numeric(true)
        .subtitle("Target in WMT")
        .title("Limonite Sales")
        .tooltip_text("Does not include waste and oversize materials.")
        .build();
    let sa_sales_sap = SpinRow::builder()
        .adjustment(&adj_sales_sap)
        .climb_rate(50000.0)
        .digits(0)
        .numeric(true)
        .subtitle("Target in WMT")
        .title("Saprolite Sales")
        .tooltip_text("Does not include waste ore oversize materials.")
        .build();
    let switcher = ViewSwitcher::new();
    let theme = IconTheme::for_display(&display);
    let title = WindowTitle::new(TITLE, SUB_TITLE);
    let toast_overlay = ToastOverlay::new();
    let view_stack = ViewStack::new();
    let window = ApplicationWindow::new(app);

    box_page_block_model.append(&box_page_block_model_parameters);
    box_page_block_model.append(&button_db);
    box_page_block_model.append(&button_bm);
    box_page_block_model.append(&button_ex);
    box_page_block_model_parameters.append(&db_box);
    box_page_block_model_parameters.append(&field_box);
    box_page_simulated_annealing.append(&box_page_simulated_annealing_parameters);
    box_page_simulated_annealing.append(&button_bm_sa);
    box_page_simulated_annealing.append(&button_gd);
    box_page_simulated_annealing.append(&button_sa);
    box_page_simulated_annealing.append(&button_ex_sa);
    box_page_simulated_annealing_parameters.append(&sa_box_l);
    box_page_simulated_annealing_parameters.append(&sa_box_r);
    button_bm.set_child(Some(&buttoncontent_bm));
    button_bm.set_visible(false);
    button_bm_sa.set_child(Some(&buttoncontent_bm_sa));
    button_bm_sa.set_visible(false);
    button_db.set_child(Some(&buttoncontent_db));
    button_ex.set_child(Some(&buttoncontent_ex));
    button_ex.set_visible(false);
    button_ex_sa.set_child(Some(&buttoncontent_ex_sa));
    button_ex_sa.set_visible(false);
    button_gd.set_child(Some(&buttoncontent_gd));
    button_gd.set_visible(false);
    button_sa.set_child(Some(&buttoncontent_sa));
    button_sa.set_visible(false);
    db_box.append(&db_host);
    db_box.append(&db_user);
    db_box.append(&db_password);
    db_box.append(&db_name);
    db_box.append(&db_schema);
    db_box.append(&db_table);
    db_box.append(&db_postfix);
    db_box.set_hexpand(true);
    db_box.set_size_request(330, -1);
    db_box.set_vexpand(true);
    field_box.append(&db_remaining);
    field_box.append(&db_value_lim);
    field_box.append(&db_value_sap);
    field_box.append(&db_value_rck);
    field_box.append(&db_rank);
    field_box.append(&db_ore_lim);
    field_box.append(&db_ore_sap);
    field_box.set_hexpand(true);
    field_box.set_size_request(460, -1);
    field_box.set_vexpand(true);
    header_bar.pack_start(&switcher);
    header_bar.set_title_widget(Some(&title));
    g_box.append(&header_bar);
    g_box.append(&view_stack);
    g_box.set_hexpand(true);
    g_box.set_vexpand(true);
    sa_box_l.append(&sa_max_mining);
    sa_box_l.append(&sa_inventory_lim_dmt);
    sa_box_l.append(&sa_moisture_lim);
    sa_box_l.append(&db_recovery_lim);
    sa_box_l.append(&sa_sales_lim);
    sa_box_l.set_hexpand(true);
    sa_box_l.set_vexpand(true);
    sa_box_r.append(&sa_max_production);
    sa_box_r.append(&sa_inventory_lim_ni);
    sa_box_r.append(&sa_moisture_sap);
    sa_box_r.append(&sa_recovery_sap);
    sa_box_r.append(&sa_sales_sap);
    sa_box_r.set_hexpand(true);
    sa_box_r.set_vexpand(true);
    switcher.set_stack(Some(&view_stack));
    theme.add_resource_path("/com/gtk_rs/lomoptim/icons");
    toast_overlay.set_child(Some(&g_box));
    toast_overlay.set_hexpand(true);
    toast_overlay.set_vexpand(true);
    view_stack.add_titled_with_icon(
        &box_page_block_model,
        Some("page1"),
        "Block Model Database",
        "block",
    );
    view_stack.add_titled_with_icon(
        &box_page_simulated_annealing,
        Some("page2"),
        "Simulated Annealing",
        "sa",
    );
    view_stack.set_hexpand(true);
    view_stack.set_vexpand(true);
    window.set_content(Some(&toast_overlay));

    match read_to_string(block_model_clone_c.lock().unwrap().config_path()) {
        Ok(path) => {
            let json: Config = from_str(&path).expect("Config not parsed");
            db_host.set_text(&json.db_host.unwrap_or_else(|| "".to_string()));
            db_name.set_text(&json.db_name.unwrap_or_else(|| "".to_string()));
            db_ore_lim.set_text(&json.db_ore_lim.unwrap_or_else(|| "".to_string()));
            db_ore_sap.set_text(&json.db_ore_sap.unwrap_or_else(|| "".to_string()));
            db_password.set_text(&json.db_password.unwrap_or_else(|| "".to_string()));
            db_postfix.set_text(&json.db_postfix.unwrap_or_else(|| "".to_string()));
            db_rank.set_text(&json.db_rank.unwrap_or_else(|| "".to_string()));
            db_recovery_lim.set_text(&json.db_recovery_lim.unwrap_or_else(|| "".to_string()));
            db_remaining.set_text(&json.db_remaining.unwrap_or_else(|| "".to_string()));
            db_schema.set_text(&json.db_schema.unwrap_or_else(|| "".to_string()));
            db_table.set_text(&json.db_table.unwrap_or_else(|| "".to_string()));
            db_user.set_text(&json.db_user.unwrap_or_else(|| "".to_string()));
            db_value_lim.set_text(&json.db_value_lim.unwrap_or_else(|| "".to_string()));
            db_value_rck.set_text(&json.db_value_rck.unwrap_or_else(|| "".to_string()));
            db_value_sap.set_text(&json.db_value_sap.unwrap_or_else(|| "".to_string()));
            if let Some(value) = json.inventory_lim_dmt {
                sa_inventory_lim_dmt.set_value(value);
            }
            if let Some(value) = json.inventory_lim_ni {
                sa_inventory_lim_ni.set_value(value);
            }
            if let Some(value) = json.max_mining {
                sa_max_mining.set_value(value);
            }
            if let Some(value) = json.max_production {
                sa_max_production.set_value(value);
            }
            if let Some(value) = json.moisture_lim {
                sa_moisture_lim.set_value(value);
            }
            if let Some(value) = json.moisture_sap {
                sa_moisture_sap.set_value(value);
            }
            if let Some(value) = json.recovery_sap {
                sa_recovery_sap.set_value(value);
            }
            if let Some(value) = json.sales_lim {
                sa_sales_lim.set_value(value);
            }
            if let Some(value) = json.sales_sap {
                sa_sales_sap.set_value(value);
            }
        }
        Err(e) => println!("Config file not read: {}", e),
    }

    button_bm.connect_clicked(glib::clone!(
        #[weak]
        button_bm,
        #[weak]
        button_bm_sa,
        #[weak]
        button_ex,
        #[weak]
        buttoncontent_bm,
        #[weak]
        buttoncontent_ex,
        #[weak]
        db_ore_lim,
        #[weak]
        db_ore_sap,
        #[weak]
        db_postfix,
        #[weak]
        db_rank,
        #[weak]
        db_recovery_lim,
        #[weak]
        db_remaining,
        #[weak]
        db_schema,
        #[weak]
        db_table,
        #[weak]
        db_value_lim,
        #[weak]
        db_value_rck,
        #[weak]
        db_value_sap,
        #[weak]
        sa_inventory_lim_dmt,
        #[weak]
        sa_inventory_lim_ni,
        #[weak]
        sa_max_mining,
        #[weak]
        sa_max_production,
        #[weak]
        sa_moisture_lim,
        #[weak]
        sa_moisture_sap,
        #[weak]
        sa_recovery_sap,
        #[weak]
        sa_sales_lim,
        #[weak]
        sa_sales_sap,
        #[weak]
        toast_overlay,
        move |_| {
            button_bm.set_sensitive(false);
            button_bm_sa.set_visible(false);
            button_ex.set_visible(false);
            buttoncontent_bm.set_icon_name("task");
            buttoncontent_ex.set_icon_name("task");
            db_remaining.set_editable(false);
            db_schema.set_editable(false);
            db_table.set_editable(false);
            db_value_lim.set_editable(false);
            db_value_rck.set_editable(false);
            db_value_sap.set_editable(false);
            let bm_clone = Arc::clone(&block_model);
            {
                let mut bm = bm_clone.lock().unwrap();
                bm.set_db_ore_lim(db_ore_lim.text().to_string());
                bm.set_db_ore_sap(db_ore_sap.text().to_string());
                bm.set_db_postfix(db_postfix.text().to_string());
                bm.set_db_rank(db_rank.text().to_string());
                bm.set_db_recovery_lim(db_recovery_lim.text().to_string());
                bm.set_db_remaining(db_remaining.text().to_string());
                bm.set_db_schema(db_schema.text().to_string());
                bm.set_db_table(db_table.text().to_string());
                bm.set_db_value_lim(db_value_lim.text().to_string());
                bm.set_db_value_rck(db_value_rck.text().to_string());
                bm.set_db_value_sap(db_value_sap.text().to_string());
                bm.set_inventory_lim_dmt(sa_inventory_lim_dmt.value());
                bm.set_inventory_lim_ni(sa_inventory_lim_ni.value());
                bm.set_max_mining(sa_max_mining.value());
                bm.set_max_production(sa_max_production.value());
                bm.set_moisture_lim(sa_moisture_lim.value());
                bm.set_moisture_sap(sa_moisture_sap.value());
                bm.set_recovery_sap(sa_recovery_sap.value());
                bm.set_sales_lim(sa_sales_lim.value());
                bm.set_sales_sap(sa_sales_sap.value());
                let _ = bm.save_config().expect("Config not saved.`");
            }
            let spinner = Spinner::new();
            let spin_box = Box::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .build();
            let spin_label = Label::new(Some("Importing block model..."));
            spin_box.append(&spinner);
            spin_box.append(&spin_label);
            let spin_toast = Toast::builder().custom_title(&spin_box).timeout(0).build();
            toast_overlay.add_toast(spin_toast);
            MainContext::default().spawn_local(async move {
                match bm_clone
                    .lock()
                    .unwrap()
                    .initialize_blockmodel(&spin_label)
                    .await
                {
                    Ok(_) => {
                        button_bm.set_sensitive(true);
                        button_ex.set_visible(true);
                        buttoncontent_bm.set_icon_name("check");
                        db_remaining.set_editable(true);
                        db_schema.set_editable(true);
                        db_table.set_editable(true);
                        db_value_lim.set_editable(true);
                        db_value_rck.set_editable(true);
                        db_value_sap.set_editable(true);
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new("Block Model initialized."));
                    }
                    Err(e) => {
                        button_bm.set_sensitive(true);
                        buttoncontent_bm.set_icon_name("task");
                        db_remaining.set_editable(true);
                        db_schema.set_editable(true);
                        db_table.set_editable(true);
                        db_value_lim.set_editable(true);
                        db_value_rck.set_editable(true);
                        db_value_sap.set_editable(true);
                        toast_overlay.dismiss_all();
                        if let Some(source) = e.source() {
                            toast_overlay.add_toast(Toast::new(
                                format!("Block Model import failed: {}", source).as_str(),
                            ));
                        } else {
                            toast_overlay.add_toast(Toast::new(
                                format!("Block Model import failed: {}", e.to_string()).as_str(),
                            ));
                        }
                    }
                }
            });
        }
    ));
    button_bm_sa.connect_clicked(glib::clone!(
        #[weak]
        button_bm,
        #[weak]
        button_bm_sa,
        #[weak]
        button_ex,
        #[weak]
        button_gd,
        #[weak]
        buttoncontent_bm_sa,
        #[weak]
        db_ore_lim,
        #[weak]
        db_ore_sap,
        #[weak]
        db_postfix,
        #[weak]
        db_rank,
        #[weak]
        db_recovery_lim,
        #[weak]
        db_remaining,
        #[weak]
        db_schema,
        #[weak]
        db_table,
        #[weak]
        db_value_lim,
        #[weak]
        db_value_rck,
        #[weak]
        db_value_sap,
        #[weak]
        toast_overlay,
        #[weak]
        view_stack,
        move |_| {
            button_bm.set_sensitive(false);
            button_bm_sa.set_sensitive(false);
            button_ex.set_sensitive(false);
            db_ore_lim.set_editable(false);
            db_ore_sap.set_editable(false);
            db_postfix.set_editable(false);
            db_rank.set_editable(false);
            db_recovery_lim.set_editable(false);
            db_remaining.set_editable(false);
            db_schema.set_editable(false);
            db_table.set_editable(false);
            db_value_lim.set_editable(false);
            db_value_rck.set_editable(false);
            db_value_sap.set_editable(false);
            let bm_clone = Arc::clone(&block_model_clone_d);
            {
                let mut bm = bm_clone.lock().unwrap();
                bm.set_db_ore_lim(db_ore_lim.text().to_string());
                bm.set_db_ore_sap(db_ore_sap.text().to_string());
                bm.set_db_postfix(db_postfix.text().to_string());
                bm.set_db_rank(db_rank.text().to_string());
                bm.set_db_recovery_lim(db_recovery_lim.text().to_string());
                bm.set_db_remaining(db_remaining.text().to_string());
                bm.set_db_schema(db_schema.text().to_string());
                bm.set_db_table(db_table.text().to_string());
                bm.set_db_value_lim(db_value_lim.text().to_string());
                bm.set_db_value_rck(db_value_rck.text().to_string());
                bm.set_db_value_sap(db_value_sap.text().to_string());
                let _ = bm.save_config().expect("Config not saved.");
            }
            let spinner = Spinner::new();
            let spin_box = Box::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .build();
            let spin_label = Label::new(Some("Importing LOM Block Model..."));
            spin_box.append(&spinner);
            spin_box.append(&spin_label);
            let spin_toast = Toast::builder().custom_title(&spin_box).timeout(0).build();
            toast_overlay.add_toast(spin_toast);
            MainContext::default().spawn_local(async move {
                match bm_clone
                    .lock()
                    .unwrap()
                    .initialize_blockmodel_sa(&spin_label)
                    .await
                {
                    Ok(_) => {
                        button_gd.set_visible(true);
                        buttoncontent_bm_sa.set_icon_name("check");
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new("LOM Block Model Initialized."));
                        view_stack.set_visible_child_name("page2");
                    }
                    Err(e) => {
                        button_bm.set_sensitive(true);
                        button_bm_sa.set_sensitive(true);
                        button_ex.set_sensitive(true);
                        db_ore_lim.set_editable(true);
                        db_ore_sap.set_editable(true);
                        db_postfix.set_editable(true);
                        db_rank.set_editable(true);
                        db_recovery_lim.set_editable(true);
                        db_remaining.set_editable(true);
                        db_schema.set_editable(true);
                        db_table.set_editable(true);
                        db_value_lim.set_editable(true);
                        db_value_rck.set_editable(true);
                        db_value_sap.set_editable(true);
                        toast_overlay.dismiss_all();
                        if let Some(source) = e.source() {
                            toast_overlay.add_toast(Toast::new(
                                format!("Block Model import failed: {}", source).as_str(),
                            ));
                        } else {
                            toast_overlay.add_toast(Toast::new(
                                format!("Block Model import failed: {}", e.to_string()).as_str(),
                            ));
                        }
                    }
                }
            });
        }
    ));
    button_db.connect_clicked(glib::clone!(
        #[weak]
        button_bm,
        #[weak]
        button_db,
        #[weak]
        button_ex,
        #[weak]
        buttoncontent_bm,
        #[weak]
        buttoncontent_db,
        #[weak]
        buttoncontent_ex,
        #[weak]
        db_host,
        #[weak]
        db_name,
        #[weak]
        db_ore_lim,
        #[weak]
        db_ore_sap,
        #[weak]
        db_password,
        #[weak]
        db_postfix,
        #[weak]
        db_rank,
        #[weak]
        db_recovery_lim,
        #[weak]
        db_remaining,
        #[weak]
        db_schema,
        #[weak]
        db_table,
        #[weak]
        db_user,
        #[weak]
        db_value_lim,
        #[weak]
        db_value_rck,
        #[weak]
        db_value_sap,
        #[weak]
        sa_inventory_lim_dmt,
        #[weak]
        sa_inventory_lim_ni,
        #[weak]
        sa_max_mining,
        #[weak]
        sa_max_production,
        #[weak]
        sa_moisture_lim,
        #[weak]
        sa_moisture_sap,
        #[weak]
        sa_recovery_sap,
        #[weak]
        sa_sales_lim,
        #[weak]
        sa_sales_sap,
        #[weak]
        toast_overlay,
        move |_| {
            button_db.set_sensitive(false);
            button_ex.set_visible(false);
            buttoncontent_bm.set_icon_name("task");
            buttoncontent_ex.set_icon_name("task");
            let bm_clone = Arc::clone(&block_model_clone_a);
            {
                let mut bm = bm_clone.lock().unwrap();
                bm.set_db_host(db_host.text().to_string());
                bm.set_db_name(db_name.text().to_string());
                bm.set_db_ore_lim(db_ore_lim.text().to_string());
                bm.set_db_ore_sap(db_ore_sap.text().to_string());
                bm.set_db_password(db_password.text().to_string());
                bm.set_db_postfix(db_postfix.text().to_string());
                bm.set_db_rank(db_rank.text().to_string());
                bm.set_db_recovery_lim(db_recovery_lim.text().to_string());
                bm.set_db_remaining(db_remaining.text().to_string());
                bm.set_db_schema(db_schema.text().to_string());
                bm.set_db_table(db_table.text().to_string());
                bm.set_db_user(db_user.text().to_string());
                bm.set_db_value_lim(db_value_lim.text().to_string());
                bm.set_db_value_rck(db_value_rck.text().to_string());
                bm.set_db_value_sap(db_value_sap.text().to_string());
                bm.set_inventory_lim_dmt(sa_inventory_lim_dmt.value());
                bm.set_inventory_lim_ni(sa_inventory_lim_ni.value());
                bm.set_max_mining(sa_max_mining.value());
                bm.set_max_production(sa_max_production.value());
                bm.set_moisture_lim(sa_moisture_lim.value());
                bm.set_moisture_sap(sa_moisture_sap.value());
                bm.set_recovery_sap(sa_recovery_sap.value());
                bm.set_sales_lim(sa_sales_lim.value());
                bm.set_sales_sap(sa_sales_sap.value());
                let _ = bm.save_config().expect("Config not saved.");
            }
            MainContext::default().spawn_local(async move {
                match bm_clone.lock().unwrap().connect().await {
                    Ok(_) => {
                        button_bm.set_visible(true);
                        buttoncontent_db.set_icon_name("check");
                        db_host.set_editable(false);
                        db_name.set_editable(false);
                        db_password.set_editable(false);
                        db_user.set_editable(false);
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new("Connection Successful"));
                    }
                    Err(e) => {
                        button_bm.set_visible(false);
                        button_db.set_sensitive(true);
                        buttoncontent_db.set_icon_name("task");
                        toast_overlay.dismiss_all();
                        if let Some(source) = e.source() {
                            toast_overlay.add_toast(Toast::new(
                                format!("Connection Failed: {}", source).as_str(),
                            ));
                        } else {
                            toast_overlay.add_toast(Toast::new(
                                format!("Connection Failed: {}", e.to_string()).as_str(),
                            ));
                        }
                    }
                }
            });
        }
    ));
    button_ex.connect_clicked(glib::clone!(
        #[weak]
        button_bm,
        #[weak]
        button_bm_sa,
        #[weak]
        button_ex,
        #[weak]
        buttoncontent_ex,
        #[weak]
        db_postfix,
        #[weak]
        toast_overlay,
        move |_| {
            db_postfix.set_editable(false);
            let spinner = Spinner::new();
            let spin_box = Box::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .build();
            let spin_label = Label::new(Some("Solving maximum flow..."));
            spin_box.append(&spinner);
            spin_box.append(&spin_label);
            let spin_toast = Toast::builder().custom_title(&spin_box).timeout(0).build();
            toast_overlay.add_toast(spin_toast);
            button_bm.set_sensitive(false);
            button_ex.set_sensitive(false);
            let bm = Arc::clone(&block_model_clone_b);
            let bm_clone = Arc::clone(&block_model_clone_b);
            let bm_clone2 = Arc::clone(&block_model_clone_b);
            {
                let mut bm_mut = bm_clone.lock().unwrap();
                bm_mut.set_db_postfix(db_postfix.text().to_string());
                let _ = bm_mut.save_config().expect("Config not saved.");
            }
            MainContext::default().spawn_local(async move {
                match get_maxflow(bm).await {
                    Ok(cap) => {
                        let spinner = Spinner::new();
                        let spin_box = Box::builder()
                            .orientation(Orientation::Horizontal)
                            .spacing(12)
                            .build();
                        let spin_label = Label::new(Some(
                            format!("Exporting LOM with max flow: {}", cap).as_str(),
                        ));
                        spin_box.append(&spinner);
                        spin_box.append(&spin_label);
                        let spin_toast =
                            Toast::builder().custom_title(&spin_box).timeout(0).build();
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(spin_toast);
                        match export_lom(bm_clone2, &spin_label).await {
                            Ok(_) => {
                                button_bm.set_sensitive(true);
                                button_bm_sa.set_visible(true);
                                button_ex.set_sensitive(true);
                                buttoncontent_ex.set_icon_name("check");
                                db_postfix.set_editable(true);
                                toast_overlay.dismiss_all();
                                toast_overlay.add_toast(Toast::new("Life of Mine Exported"));
                            }
                            Err(e) => {
                                button_bm.set_sensitive(true);
                                button_ex.set_sensitive(true);
                                buttoncontent_ex.set_icon_name("task");
                                db_postfix.set_editable(true);
                                toast_overlay.dismiss_all();
                                if let Some(source) = e.source() {
                                    toast_overlay.add_toast(Toast::new(
                                        format!("LOM Export Failed: {}", source).as_str(),
                                    ));
                                } else {
                                    toast_overlay.add_toast(Toast::new(
                                        format!("LOM Exort Failed: {}", e.to_string()).as_str(),
                                    ));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        db_postfix.set_editable(true);
                        toast_overlay.add_toast(Toast::new(
                            format!("Max flow not computed: {}", e.to_string()).as_str(),
                        ));
                    }
                }
            });
        }
    ));
    button_gd.connect_clicked(glib::clone!(
        #[weak]
        button_gd,
        #[weak]
        buttoncontent_gd,
        #[weak]
        button_sa,
        #[weak]
        sa_inventory_lim_dmt,
        #[weak]
        sa_inventory_lim_ni,
        #[weak]
        sa_max_mining,
        #[weak]
        sa_max_production,
        #[weak]
        sa_moisture_lim,
        #[weak]
        sa_moisture_sap,
        #[weak]
        sa_recovery_sap,
        #[weak]
        sa_sales_lim,
        #[weak]
        sa_sales_sap,
        #[weak]
        toast_overlay,
        move |_| {
            sa_inventory_lim_dmt.set_editable(false);
            sa_inventory_lim_ni.set_editable(false);
            sa_max_mining.set_editable(false);
            sa_max_production.set_editable(false);
            sa_moisture_lim.set_editable(false);
            sa_moisture_sap.set_editable(false);
            sa_recovery_sap.set_editable(false);
            sa_sales_lim.set_editable(false);
            sa_sales_sap.set_editable(false);
            let bm_clone = Arc::clone(&block_model_clone_e);
            {
                let mut bm = bm_clone.lock().unwrap();
                bm.set_inventory_lim_dmt(sa_inventory_lim_dmt.value());
                bm.set_inventory_lim_ni(sa_inventory_lim_ni.value());
                bm.set_max_mining(sa_max_mining.value());
                bm.set_max_production(sa_max_production.value());
                bm.set_moisture_lim(sa_moisture_lim.value());
                bm.set_moisture_sap(sa_moisture_sap.value());
                bm.set_recovery_sap(sa_recovery_sap.value());
                bm.set_sales_lim(sa_sales_lim.value());
                bm.set_sales_sap(sa_sales_sap.value());
                let _ = bm.save_config().expect("Config not saved.");
            }
            let spinner = Spinner::new();
            let spin_box = Box::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .build();
            let spin_label = Label::new(Some("Assigning years greedily..."));
            spin_box.append(&spinner);
            spin_box.append(&spin_label);
            let spin_toast = Toast::builder().custom_title(&spin_box).timeout(0).build();
            toast_overlay.add_toast(spin_toast);
            button_gd.set_sensitive(false);
            MainContext::default().spawn_local(async move {
                match schedule_greedy(bm_clone).await {
                    Ok(_) => {
                        button_sa.set_visible(true);
                        buttoncontent_gd.set_icon_name("check");
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new("Greedy assignment completed."));
                    }
                    Err(e) => {
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new(
                            format!("Greedy assignment failed: {}", e.to_string()).as_str(),
                        ));
                    }
                };
            });
        }
    ));
    button_sa.connect_clicked(glib::clone!(
        #[weak]
        toast_overlay,
        move |_| {
            let bm = Arc::clone(&block_model_clone_f);
            let spinner = Spinner::new();
            let spin_box = Box::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .build();
            let spin_label = Label::new(Some("Exporting greedy schedule..."));
            spin_box.append(&spinner);
            spin_box.append(&spin_label);
            let spin_toast = Toast::builder().custom_title(&spin_box).timeout(0).build();
            toast_overlay.add_toast(spin_toast);
            MainContext::default().spawn_local(async move {
                match export_schedule(bm, "greedy".to_string(), &spin_label).await {
                    Ok(_) => {
                        toast_overlay.dismiss_all();
                        toast_overlay.add_toast(Toast::new("Greedy schedule exported."));
                    }
                    Err(e) => {
                        toast_overlay.dismiss_all();
                        if let Some(source) = e.source() {
                            toast_overlay.add_toast(Toast::new(
                                format!("Greedy Schedule Export Failed: {}", source).as_str(),
                            ));
                        } else {
                            toast_overlay.add_toast(Toast::new(
                                format!("Greedy Schedule Export Failed: {}", e.to_string())
                                    .as_str(),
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
    if let Ok(resource) = Resource::load("data/resources.gresource") {
        resources_register(&resource);
    } else {
        eprintln!("Failed to load resource");
    }
    app.connect_activate(build_ui);
    app.run()
}
