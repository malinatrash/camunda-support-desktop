use gpui_kit::component::ActiveTheme;
use gpui_kit::component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gpui_kit::*;

use super::BpmnView;

impl BpmnView {
    // Путь до открытого подпроцесса в левом верхнем углу, на корневом уровне не показывается.
    pub(super) fn breadcrumbs(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.plane.as_ref()?;
        let mut path = vec![(None, tr!("bpmn.root"))];
        path.extend(self.source.trail(self.plane.as_deref()).into_iter().map(|node| {
            let name = node.name.clone().unwrap_or_else(|| node.id.clone());
            (Some(node.id.clone()), SharedString::from(name))
        }));
        let items = path.into_iter().map(|(plane, label)| {
            let item = BreadcrumbItem::new(label).truncate();
            if plane == self.plane { item } else { item.on_click(cx.listener(move |this, _, _, cx| this.open_level(plane.clone(), cx))) }
        });
        Some(
            div()
                .absolute()
                .top_2()
                .left_2()
                .max_w(relative(0.6))
                .px_3()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Breadcrumb::new().children(items)),
        )
    }
}
