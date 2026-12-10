use std::{
    fs::{File, OpenOptions},
    os::fd::{AsFd, BorrowedFd},
};

use anyhow::{Result, bail};
use drm::{
    ClientCapability, Device as _,
    control::{self, Device as _, crtc, plane, property},
};

const CURSOR_PLANE_TYPE: u64 = 2;

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl control::Device for Card {}

struct CursorPlane {
    handle: plane::Handle,
    x: property::Handle,
    y: property::Handle,
}

fn find_property(
    card: &Card,
    plane: plane::Handle,
    name: &str,
) -> Result<Option<(property::Handle, u64)>> {
    let props = card.get_properties(plane)?;
    let (handles, values) = props.as_props_and_values();
    for (&handle, &value) in handles.iter().zip(values) {
        if card.get_property(handle)?.name().to_bytes() == name.as_bytes() {
            return Ok(Some((handle, value)));
        }
    }
    Ok(None)
}

fn connector_crtc(card: &Card, name: &str) -> Result<Option<crtc::Handle>> {
    for &handle in card.resource_handles()?.connectors() {
        let connector = card.get_connector(handle, false)?;
        if connector.to_string() != name {
            continue;
        }
        return Ok(match connector.current_encoder() {
            Some(encoder) => card.get_encoder(encoder)?.crtc(),
            None => None,
        });
    }
    Ok(None)
}

fn cursor_planes(card: &Card) -> Result<Vec<CursorPlane>> {
    let mut planes = Vec::new();
    for handle in card.plane_handles()? {
        if find_property(card, handle, "type")?.map(|(_, value)| value) != Some(CURSOR_PLANE_TYPE) {
            continue;
        }
        if let (Some((x, _)), Some((y, _))) = (
            find_property(card, handle, "CRTC_X")?,
            find_property(card, handle, "CRTC_Y")?,
        ) {
            planes.push(CursorPlane { handle, x, y });
        }
    }
    Ok(planes)
}

fn position(card: &Card, plane: &CursorPlane) -> Result<(i64, i64)> {
    let props = card.get_properties(plane.handle)?;
    let (handles, values) = props.as_props_and_values();
    let value = |wanted| {
        handles
            .iter()
            .zip(values)
            .find_map(|(&handle, &value)| (handle == wanted).then_some(value as i64))
            .unwrap_or_default()
    };
    Ok((value(plane.x), value(plane.y)))
}

fn open_card(connector: &str) -> Result<(Card, crtc::Handle)> {
    for index in 0..16 {
        let Ok(file) = OpenOptions::new()
            .read(true)
            .open(format!("/dev/dri/card{index}"))
        else {
            continue;
        };
        let card = Card(file);
        let capable = [ClientCapability::UniversalPlanes, ClientCapability::Atomic]
            .into_iter()
            .all(|capability| card.set_client_capability(capability, true).is_ok());
        if !capable {
            continue;
        }
        if let Some(crtc) = connector_crtc(&card, connector)? {
            return Ok((card, crtc));
        }
    }
    bail!("no active CRTC drives connector {connector}")
}

pub struct Tracker {
    card: Card,
    crtc: crtc::Handle,
    planes: Vec<CursorPlane>,
}

impl Tracker {
    pub fn open(connector: &str) -> Result<Self> {
        let (card, crtc) = open_card(connector)?;
        let planes = cursor_planes(&card)?;
        if planes.is_empty() {
            bail!("no cursor plane found for {connector}");
        }
        Ok(Self { card, crtc, planes })
    }

    pub fn position(&self) -> Result<Option<(i64, i64)>> {
        for plane in &self.planes {
            if self.card.get_plane(plane.handle)?.crtc() == Some(self.crtc) {
                return position(&self.card, plane).map(Some);
            }
        }
        Ok(None)
    }
}
