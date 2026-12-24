use std::sync::Arc;

use camunda_core::models::BpmnDiagram;
use gpui_kit::Context;

use super::{BpmnView, Highlights};

impl BpmnView {
    // Переход на уровень подпроцесса или обратно, у каждого уровня свои зум и сдвиг.
    pub(super) fn open_level(&mut self, plane: Option<String>, cx: &mut Context<Self>) {
        if let Some(camera) = self.transform.take() {
            self.cameras.insert(self.plane.clone(), camera);
        }
        self.transform = self.cameras.remove(&plane);
        self.diagram = Arc::new(self.source.level(plane.as_deref()));
        self.labels.borrow_mut().clear();
        self.plane = plane;
        cx.notify();
    }
}

impl Highlights {
    // Активные шаги и инциденты внутри свёрнутых подпроцессов видны и на самих подпроцессах.
    pub(super) fn rolled_up(mut self, diagram: &BpmnDiagram) -> Self {
        let parents = |id: &str| diagram.trail(diagram.node(id).and_then(|node| node.plane.as_deref()));
        let active: Vec<String> = self.active.iter().flat_map(|id| parents(id)).map(|node| node.id.clone()).collect();
        let incidents: Vec<(String, usize)> =
            self.incidents.iter().flat_map(|(id, count)| parents(id).into_iter().map(|node| (node.id.clone(), *count))).collect();
        self.active.extend(active);
        for (id, count) in incidents {
            *self.incidents.entry(id).or_default() += count;
        }
        self
    }
}
