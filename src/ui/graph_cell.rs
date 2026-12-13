//! The widget for the first column: graph, branch and tag labels, subject.

use std::f64::consts::TAU;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, glib, graphene, gsk, pango};

use crate::git::RefKind;
use crate::graph::Part;
use crate::snapshot::{Row, RowKind};
use crate::ui::text_size;

const LANE_WIDTH: f32 = 14.0;
const DOT_RADIUS: f64 = 4.5;
const LINE_WIDTH: f64 = 2.0;
const ROW_PADDING: i32 = 6;
const GAP: f32 = 6.0;
/// The graph may take up this part of the column; the rest is cut off.
const MAX_GRAPH_SHARE: f32 = 0.5;
const MAX_LABELS: usize = 10;

/// Readable on both light and dark backgrounds.
const LINE_COLORS: [&str; 8] =
    ["#00b000", "#e03030", "#4070f0", "#d040d0", "#909090", "#b07040", "#f09000", "#00a0a0"];

mod imp {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct GraphCell {
        pub row: RefCell<Option<Arc<Row>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GraphCell {
        const NAME: &'static str = "GitkrabGraphCell";
        type Type = super::GraphCell;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for GraphCell {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }
    }

    impl WidgetImpl for GraphCell {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let size = match orientation {
                gtk::Orientation::Vertical => {
                    let padding = (f64::from(ROW_PADDING) * text_size::factor()).round() as i32;
                    self.obj().create_pango_layout(Some("Ág")).pixel_size().1 + padding
                }
                _ => 0,
            };
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let Some(row) = self.row.borrow().as_deref() {
                self.obj().draw(snapshot, row);
            }
        }
    }
}

glib::wrapper! {
    pub struct GraphCell(ObjectSubclass<imp::GraphCell>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for GraphCell {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl GraphCell {
    pub fn set_row(&self, row: Option<Arc<Row>>) {
        if let Some(row) = &row {
            self.update_property(&[gtk::accessible::Property::Label(row.subject())]);
        }
        self.imp().row.replace(row);
        self.queue_draw();
    }

    fn draw(&self, snapshot: &gtk::Snapshot, row: &Row) {
        let (width, height) = (self.width() as f32, self.height() as f32);
        let scale = text_size::factor() as f32;
        let wanted = (row.graph.width() as f32 * LANE_WIDTH + GAP) * scale;
        let graph_width = wanted.min(width * MAX_GRAPH_SHARE).ceil();
        let area = graphene::Rect::new(0.0, 0.0, graph_width, height);
        let drawn = draw_graph(&snapshot.append_cairo(&area), row, height as f64, self.color());
        debug_assert!(drawn.is_ok(), "{drawn:?}");

        let mut x = graph_width;
        for r in row.refs.iter().take(MAX_LABELS) {
            let (background, bold) = match r.kind {
                RefKind::Branch => ("#00ff00", row.head_branch.as_ref() == Some(&r.name)),
                RefKind::Tag => ("#ffff00", false),
                RefKind::Remote => ("#ffddaa", false),
                RefKind::Other => ("#ddddff", false),
            };
            x += self.draw_label(snapshot, x, &r.name, background, bold) + 4.0 * scale;
        }
        if row.refs.len() > MAX_LABELS {
            let more = format!("+{}", row.refs.len() - MAX_LABELS);
            x += self.draw_label(snapshot, x, &more, "#dddddd", false) + 4.0 * scale;
        }

        if x < width {
            let layout = self.create_pango_layout(Some(row.subject()));
            layout.set_single_paragraph_mode(true);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            layout.set_width((width - x) as i32 * pango::SCALE);
            self.draw_text(snapshot, &layout, x, &self.color());
        }
    }

    /// Draws a ref's name in a coloured box and returns the box's width.
    fn draw_label(
        &self,
        snapshot: &gtk::Snapshot,
        x: f32,
        text: &str,
        background: &str,
        bold: bool,
    ) -> f32 {
        let layout = self.create_pango_layout(Some(text));
        if bold {
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            layout.set_attributes(Some(&attributes));
        }
        let padding = (4.0 * text_size::factor() as f32).round();
        let width = layout.pixel_size().0 as f32 + 2.0 * padding;
        let bounds = graphene::Rect::new(x + 0.5, 2.5, width - 1.0, self.height() as f32 - 5.0);
        let outline = gsk::RoundedRect::from_rect(bounds, 3.0);
        snapshot.push_rounded_clip(&outline);
        snapshot.append_color(&parse_color(background), &bounds);
        snapshot.pop();
        snapshot.append_border(&outline, &[1.0; 4], &[parse_color("#606060"); 4]);
        self.draw_text(snapshot, &layout, x + padding, &gdk::RGBA::BLACK);
        width
    }

    /// Draws the text vertically centred.
    fn draw_text(
        &self,
        snapshot: &gtk::Snapshot,
        layout: &pango::Layout,
        x: f32,
        color: &gdk::RGBA,
    ) {
        let y = (self.height() - layout.pixel_size().1) / 2;
        snapshot.save();
        snapshot.translate(&graphene::Point::new(x, y as f32));
        snapshot.append_layout(layout, color);
        snapshot.restore();
    }
}

fn draw_graph(
    cr: &cairo::Context,
    row: &Row,
    height: f64,
    foreground: gdk::RGBA,
) -> Result<(), cairo::Error> {
    let scale = text_size::factor();
    let lane_x = |lane: u16| ((lane as f64 + 0.5) * LANE_WIDTH as f64 + 2.0) * scale;
    let (dot_x, dot_y) = (lane_x(row.graph.lane), height / 2.0);

    cr.set_line_width(LINE_WIDTH * scale);
    for line in &row.graph.lines {
        let x = lane_x(line.lane);
        set_color(cr, &parse_color(LINE_COLORS[line.color as usize % LINE_COLORS.len()]));
        let edge_y = match line.part {
            Part::Through | Part::Into => 0.0,
            Part::OutOf => height,
        };
        cr.move_to(x, edge_y);
        if line.part == Part::Through {
            cr.line_to(x, height);
        } else {
            // Leaves the edge vertically, so that it continues the line in
            // the neighbouring row without a kink.
            cr.curve_to(x, dot_y, x, dot_y, dot_x, dot_y);
        }
        cr.stroke()?;
    }

    let fill = match row.kind {
        RowKind::Unstaged => "#ff0000",
        RowKind::Staged => "#00ff00",
        RowKind::Commit(_) if row.is_head => "#ffff00",
        RowKind::Commit(_) => "#6090ff",
    };
    cr.arc(dot_x, dot_y, DOT_RADIUS * scale, 0.0, TAU);
    set_color(cr, &parse_color(fill));
    cr.fill_preserve()?;
    set_color(cr, &foreground);
    cr.set_line_width(1.0);
    cr.stroke()
}

fn set_color(cr: &cairo::Context, color: &gdk::RGBA) {
    let [r, g, b, a] = [color.red(), color.green(), color.blue(), color.alpha()].map(f64::from);
    cr.set_source_rgba(r, g, b, a);
}

fn parse_color(text: &str) -> gdk::RGBA {
    gdk::RGBA::parse(text).expect("colours in this file are valid")
}
