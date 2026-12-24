use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node};

use crate::models::{BpmnDiagram, BpmnEdge, BpmnNode, BpmnPoint, LoopMarker};

// Разбирает BPMN XML в каталог узлов и переходов по BPMNShape/BPMNEdge; roxmltree не раскрывает внешние сущности.
pub fn parse_bpmn(xml: &str) -> Result<BpmnDiagram, String> {
    if xml.trim().is_empty() {
        return Ok(BpmnDiagram::default());
    }
    let document = Document::parse(xml).map_err(|error| rust_i18n::t!("core.bpmn.parse_failed", error = error).to_string())?;
    let elements: Vec<Node> = document.descendants().filter(Node::is_element).collect();
    let semantic_by_id: HashMap<&str, Node> =
        elements.iter().filter_map(|element| non_blank(element.attribute("id")).map(|id| (id, *element))).collect();
    let collapsed: HashSet<&str> = elements
        .iter()
        .filter(|element| element.tag_name().name() == "BPMNShape" && element.attribute("isExpanded") != Some("true"))
        .filter_map(|shape| non_blank(shape.attribute("bpmnElement")))
        .filter(|id| semantic_by_id.get(id).is_some_and(is_subprocess))
        .collect();

    let nodes = elements
        .iter()
        .filter(|element| element.tag_name().name() == "BPMNShape")
        .filter_map(|shape| {
            let element_id = non_blank(shape.attribute("bpmnElement"))?;
            let bounds = child_element(shape, "Bounds")?;
            let semantic = semantic_by_id.get(element_id);
            Some(BpmnNode {
                id: element_id.to_string(),
                name: semantic.and_then(|semantic| non_blank(semantic.attribute("name"))).map(str::to_string),
                node_type: semantic.map(|semantic| semantic.tag_name().name().to_string()).unwrap_or_else(|| "unknown".to_string()),
                x: float_attribute(&bounds, "x"),
                y: float_attribute(&bounds, "y"),
                width: float_attribute(&bounds, "width"),
                height: float_attribute(&bounds, "height"),
                topic: semantic.and_then(|semantic| attribute_by_local_name(semantic, "topic")).map(str::to_string),
                event_definition: semantic.and_then(event_definition),
                interrupting: semantic.is_none_or(|semantic| {
                    semantic.attribute("cancelActivity") != Some("false") && semantic.attribute("isInterrupting") != Some("false")
                }),
                loop_marker: semantic.and_then(loop_marker),
                expanded: shape.attribute("isExpanded") == Some("true"),
                triggered_by_event: semantic.is_some_and(|semantic| semantic.attribute("triggeredByEvent") == Some("true")),
                plane: semantic.and_then(|semantic| enclosing_plane(semantic, &collapsed)),
            })
        })
        .collect();

    let edges = elements
        .iter()
        .filter(|element| element.tag_name().name() == "BPMNEdge")
        .filter_map(|edge| {
            let element_id = non_blank(edge.attribute("bpmnElement"))?;
            let semantic = semantic_by_id.get(element_id);
            Some(BpmnEdge {
                id: element_id.to_string(),
                source_ref: semantic.and_then(|semantic| non_blank(semantic.attribute("sourceRef"))).map(str::to_string),
                target_ref: semantic.and_then(|semantic| non_blank(semantic.attribute("targetRef"))).map(str::to_string),
                waypoints: edge
                    .children()
                    .filter(|child| child.is_element() && child.tag_name().name() == "waypoint")
                    .map(|waypoint| BpmnPoint { x: float_attribute(&waypoint, "x"), y: float_attribute(&waypoint, "y") })
                    .collect(),
                plane: semantic.and_then(|semantic| enclosing_plane(semantic, &collapsed)),
            })
        })
        .collect();

    Ok(BpmnDiagram { nodes, edges })
}

fn is_subprocess(semantic: &Node) -> bool {
    matches!(semantic.tag_name().name(), "subProcess" | "transaction" | "adHocSubProcess")
}

// Ближайший свёрнутый подпроцесс, внутри которого лежит элемент.
fn enclosing_plane(semantic: &Node, collapsed: &HashSet<&str>) -> Option<String> {
    semantic.ancestors().skip(1).filter_map(|ancestor| ancestor.attribute("id")).find(|id| collapsed.contains(id)).map(str::to_string)
}

// «timer», «message», «error» и т. д. из первого *EventDefinition события.
fn event_definition(semantic: &Node) -> Option<String> {
    semantic
        .children()
        .filter(Node::is_element)
        .find_map(|child| child.tag_name().name().strip_suffix("EventDefinition").map(str::to_string))
}

fn loop_marker(semantic: &Node) -> Option<LoopMarker> {
    let characteristics =
        semantic.children().filter(Node::is_element).find(|child| child.tag_name().name().ends_with("LoopCharacteristics"))?;
    Some(match characteristics.tag_name().name() {
        "standardLoopCharacteristics" => LoopMarker::Standard,
        _ if characteristics.attribute("isSequential") == Some("true") => LoopMarker::Sequential,
        _ => LoopMarker::Parallel,
    })
}

fn non_blank(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

fn child_element<'a, 'input>(parent: &Node<'a, 'input>, local_name: &str) -> Option<Node<'a, 'input>> {
    parent.children().find(|child| child.is_element() && child.tag_name().name() == local_name)
}

fn attribute_by_local_name<'a>(node: &Node<'a, '_>, local_name: &str) -> Option<&'a str> {
    non_blank(node.attributes().find(|attribute| attribute.name() == local_name).map(|attribute| attribute.value()))
}

fn float_attribute(node: &Node, name: &str) -> f32 {
    node.attribute(name).and_then(|value| value.parse::<f32>().ok()).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRZI: &str = include_str!("../../tests/fixtures/drzi.bpmn");

    #[test]
    fn parses_diagram_coordinates_and_teleport_targets() {
        let diagram = parse_bpmn(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL"
    xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI"
    xmlns:dc="http://www.omg.org/spec/DD/20100524/DC"
    xmlns:di="http://www.omg.org/spec/DD/20100524/DI"
    xmlns:camunda="http://camunda.org/schema/1.0/bpmn">
  <process id="Process_1">
    <startEvent id="Start_1" name="Старт" />
    <serviceTask id="Task_1" name="Проверить клиента" camunda:type="external" camunda:topic="customer-check" />
    <sequenceFlow id="Flow_1" sourceRef="Start_1" targetRef="Task_1" />
  </process>
  <bpmndi:BPMNDiagram id="Diagram_1">
    <bpmndi:BPMNPlane id="Plane_1" bpmnElement="Process_1">
      <bpmndi:BPMNShape id="Start_shape" bpmnElement="Start_1">
        <dc:Bounds x="100" y="120" width="36" height="36" />
      </bpmndi:BPMNShape>
      <bpmndi:BPMNShape id="Task_shape" bpmnElement="Task_1">
        <dc:Bounds x="200" y="90" width="110" height="80" />
      </bpmndi:BPMNShape>
      <bpmndi:BPMNEdge id="Flow_edge" bpmnElement="Flow_1">
        <di:waypoint x="136" y="138" />
        <di:waypoint x="200" y="130" />
      </bpmndi:BPMNEdge>
    </bpmndi:BPMNPlane>
  </bpmndi:BPMNDiagram>
</definitions>"#,
        )
        .expect("диаграмма");

        assert_eq!(diagram.nodes.iter().map(|node| node.id.as_str()).collect::<Vec<_>>(), vec!["Start_1", "Task_1"]);
        let task = diagram.nodes.last().expect("узел");
        assert_eq!(task.node_type, "serviceTask");
        assert_eq!(task.topic.as_deref(), Some("customer-check"));
        assert_eq!(task.name.as_deref(), Some("Проверить клиента"));
        assert_eq!((task.x, task.y, task.width, task.height), (200.0, 90.0, 110.0, 80.0));
        let edge = &diagram.edges[0];
        assert_eq!(diagram.edges.len(), 1);
        assert_eq!(edge.waypoints.len(), 2);
        assert_eq!(edge.source_ref.as_deref(), Some("Start_1"));
        assert_eq!(edge.target_ref.as_deref(), Some("Task_1"));
        assert_eq!(diagram.teleport_targets().map(|node| node.id.as_str()).collect::<Vec<_>>(), vec!["Task_1"]);
    }

    #[test]
    fn parses_event_definitions_and_markers() {
        let diagram = parse_bpmn(
            r#"<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC">
  <process id="Process_1">
    <serviceTask id="Task_1"><multiInstanceLoopCharacteristics isSequential="true" /></serviceTask>
    <boundaryEvent id="Timer_1" attachedToRef="Task_1" cancelActivity="false"><timerEventDefinition /></boundaryEvent>
    <subProcess id="Sub_1" triggeredByEvent="true" />
  </process>
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane bpmnElement="Process_1">
    <bpmndi:BPMNShape bpmnElement="Task_1"><dc:Bounds x="0" y="0" width="100" height="80" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Timer_1"><dc:Bounds x="80" y="60" width="36" height="36" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Sub_1" isExpanded="true"><dc:Bounds x="0" y="200" width="300" height="200" /></bpmndi:BPMNShape>
  </bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</definitions>"#,
        )
        .expect("диаграмма");

        let task = diagram.node("Task_1").expect("задача");
        assert_eq!(task.loop_marker, Some(LoopMarker::Sequential));
        assert!(task.interrupting);
        let timer = diagram.node("Timer_1").expect("таймер");
        assert_eq!(timer.event_definition.as_deref(), Some("timer"));
        assert!(!timer.interrupting);
        let subprocess = diagram.node("Sub_1").expect("подпроцесс");
        assert!(subprocess.expanded && subprocess.triggered_by_event);
    }

    #[test]
    fn parses_nested_subprocess_diagrams_from_fixture() {
        let diagram = parse_bpmn(DRZI).expect("диаграмма drzi");
        assert_eq!(diagram.nodes.len(), 10);
        assert_eq!(diagram.edges.len(), 7);
        let subprocess = diagram.node("Activity_1gooqz2").expect("подпроцесс");
        assert_eq!(subprocess.node_type, "subProcess");
        assert_eq!(subprocess.name.as_deref(), Some("Подготовить изменения"));
        assert_eq!(diagram.node("Activity_approve").map(|node| node.node_type.as_str()), Some("userTask"));
        let targets: Vec<&str> = diagram.teleport_targets().map(|node| node.id.as_str()).collect();
        assert_eq!(targets, vec!["Activity_1gooqz2", "Activity_1xqooxf", "Activity_0soegtg", "Activity_approve"]);
        assert!(diagram.edges.iter().all(|edge| edge.source_ref.is_some() && edge.target_ref.is_some()));
    }

    #[test]
    fn collapsed_subprocess_content_lives_on_its_own_level() {
        let diagram = parse_bpmn(DRZI).expect("диаграмма drzi");
        let ids = |plane| diagram.level(plane).nodes.into_iter().map(|node| node.id).collect::<Vec<_>>();
        assert_eq!(ids(None), vec!["StartEvent_root", "Activity_1gooqz2", "Activity_1xqooxf", "EndEvent_root"]);
        assert_eq!(ids(Some("Activity_1gooqz2")), vec!["StartEvent_prepare", "Activity_0soegtg", "EndEvent_prepare"]);
        assert_eq!(diagram.level(None).edges.len(), 3);
        assert_eq!(diagram.level(Some("Activity_1xqooxf")).edges.len(), 2);
        assert!(diagram.is_openable("Activity_1gooqz2") && !diagram.is_openable("Activity_0soegtg"));
    }

    #[test]
    fn nested_levels_skip_expanded_subprocesses() {
        let diagram = parse_bpmn(
            r#"<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC">
  <process id="Process_1">
    <subProcess id="Outer"><subProcess id="Expanded"><subProcess id="Inner"><task id="Deep" /></subProcess></subProcess></subProcess>
    <subProcess id="Hollow" />
  </process>
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane bpmnElement="Process_1">
    <bpmndi:BPMNShape bpmnElement="Outer"><dc:Bounds x="0" y="0" width="100" height="80" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Hollow"><dc:Bounds x="200" y="0" width="100" height="80" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Expanded" isExpanded="true"><dc:Bounds x="0" y="0" width="300" height="200" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Inner" isExpanded="false"><dc:Bounds x="50" y="50" width="100" height="80" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="Deep"><dc:Bounds x="0" y="0" width="100" height="80" /></bpmndi:BPMNShape>
  </bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</definitions>"#,
        )
        .expect("диаграмма");
        let plane = |id| diagram.node(id).and_then(|node| node.plane.as_deref());
        assert_eq!((plane("Outer"), plane("Expanded"), plane("Inner"), plane("Deep")), (None, Some("Outer"), Some("Outer"), Some("Inner")));
        assert_eq!(diagram.trail(plane("Deep")).iter().map(|node| node.id.as_str()).collect::<Vec<_>>(), vec!["Outer", "Inner"]);
        assert!(!diagram.is_openable("Hollow") && !diagram.is_openable("Expanded"));
    }

    #[test]
    fn empty_xml_gives_empty_diagram_and_broken_xml_fails() {
        assert_eq!(parse_bpmn(""), Ok(BpmnDiagram::default()));
        assert_eq!(parse_bpmn("   \n"), Ok(BpmnDiagram::default()));
        assert!(parse_bpmn("<definitions><process></definitions>").is_err());
    }

    #[test]
    fn shape_without_semantic_element_is_unknown() {
        let diagram = parse_bpmn(
            r#"<definitions xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC">
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane>
    <bpmndi:BPMNShape id="s" bpmnElement="Ghost"><dc:Bounds x="1.5" y="2" width="oops" height="4" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape id="s2" bpmnElement="NoBounds" />
  </bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</definitions>"#,
        )
        .expect("диаграмма");
        assert_eq!(diagram.nodes.len(), 1);
        assert_eq!(diagram.nodes[0].node_type, "unknown");
        assert_eq!((diagram.nodes[0].x, diagram.nodes[0].width), (1.5, 0.0));
    }
}
