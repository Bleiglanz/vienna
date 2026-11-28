// Offline basemap style: Protomaps dark flavour with Appendix C overrides, served from /tiles.
import { layers, namedFlavor } from '@protomaps/basemaps'
import type { LayerSpecification, StyleSpecification } from 'maplibre-gl'
import { C } from '../lib/colors'

export const CENTER: [number, number] = [16.3738, 48.2082]
export const BBOX: [number, number, number, number] = [16.17, 48.1, 16.59, 48.33]
export const FONT = ['Noto Sans Medium']
export const FONT_REGULAR = ['Noto Sans Regular']

export function flavor() {
  const f = namedFlavor('dark')
  return {
    ...f,
    background: '#060911',
    earth: '#060911',
    water: '#0A192F',
    park_a: '#0a1510',
    park_b: '#0a1510',
    wood_a: '#0a1510',
    wood_b: '#0a1510',
    scrub_a: '#0a1510',
    scrub_b: '#0a1510',
    hospital: '#0b111c',
    industrial: '#0b111c',
    school: '#0b111c',
    pedestrian: '#0b111c',
    zoo: '#0a1510',
    aerodrome: '#0b111c',
    sand: '#0b111c',
    beach: '#0b111c',
    buildings: C.building,
    other: '#131c2e',
    minor_service: '#131c2e',
    minor_a: '#162033',
    minor_b: '#162033',
    link: '#1b2840',
    major: '#22304A',
    highway: '#22304A',
    minor_service_casing: '#060911',
    minor_casing: '#060911',
    link_casing: '#060911',
    major_casing_late: '#060911',
    major_casing_early: '#060911',
    highway_casing_late: '#060911',
    highway_casing_early: '#060911',
    railway: '#1a2234',
    boundaries: '#2b3a55',
    roads_label_minor: '#7C8AA5',
    roads_label_minor_halo: '#060911',
    roads_label_major: '#7C8AA5',
    roads_label_major_halo: '#060911',
    subplace_label: '#7C8AA5',
    subplace_label_halo: '#060911',
    city_label: '#94A3B8',
    city_label_halo: '#060911',
    state_label: '#64748B',
    state_label_halo: '#060911',
    country_label: '#64748B',
    address_label: '#4b5a74',
    address_label_halo: '#060911',
    ocean_label: '#3b4b66',
  }
}

export function basemapLayers(): LayerSpecification[] {
  return layers('protomaps', flavor(), { lang: 'de' })
    .filter((l) => l.id !== 'pois')
    .map((l) => {
      if (l.id === 'buildings') {
        // buildings from zoom 14 in the tokens of Appendix C
        return {
          ...l,
          minzoom: 14,
          paint: { 'fill-color': C.building, 'fill-outline-color': C.buildingLine, 'fill-opacity': 0.9 },
        } as LayerSpecification
      }
      return l
    })
}

export function buildStyle(origin: string, withBasemap: boolean): StyleSpecification {
  return {
    version: 8,
    glyphs: `${origin}/tiles/glyphs/{fontstack}/{range}.pbf`,
    sprite: `${origin}/tiles/sprites/dark`,
    sources: withBasemap
      ? {
          protomaps: {
            type: 'vector',
            url: `pmtiles://${origin}/tiles/vienna.pmtiles`,
            attribution: '© OpenStreetMap contributors · Protomaps',
          },
        }
      : {},
    layers: withBasemap ? basemapLayers() : [{ id: 'background', type: 'background', paint: { 'background-color': C.bg } }],
  }
}
