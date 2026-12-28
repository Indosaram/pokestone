import type { HeroClass, PokemonType } from '../assets/manifest';
import { t } from '../i18n';

export type BoardThemeId =
  | 'saffron-psychic-gym'
  | 'pewter-rock-arena'
  | 'cinnabar-volcano-caldera'
  | 'vermilion-power-plant'
  | 'laverre-fairy-garden'
  | 'celadon-rocket-hideout'
  | 'cerulean-water-stadium'
  | 'lavender-pokemon-tower'
  | 'viridian-ancient-forest';

export type CornerPosition = 'top-left' | 'bottom-right';

export type ToyKind =
  | 'psychic-crystals'
  | 'telekinetic-pendulum'
  | 'boulder-cairn'
  | 'rolling-pokeball'
  | 'volcano-cone'
  | 'forge-brazier'
  | 'tesla-coil'
  | 'dynamo-crank'
  | 'fairy-bloom'
  | 'ribbon-gazebo'
  | 'rocket-terminal'
  | 'spin-tile-pad'
  | 'water-fountain'
  | 'diving-buoy'
  | 'ghostly-lantern'
  | 'shrine-bell'
  | 'ancient-oak'
  | 'berry-stump';

export type TerrainPattern =
  | 'marble-inlay'
  | 'sandstone-cobble'
  | 'basalt-fissure'
  | 'riveted-concrete'
  | 'mossy-limestone'
  | 'walnut-slate'
  | 'travertine-pool'
  | 'temple-flagstone'
  | 'forest-clearing';

export interface CornerToyConfig {
  id: string;
  name: string;
  kind: ToyKind;
  corner: CornerPosition;
  position: [number, number, number];
  interactionLabel: string;
  primaryColor: string;
  accentColor: string;
}

export interface BoardPalette {
  /** Base stone/earth/wood tabletop surface */
  surfacePrimary: string;
  surfaceSecondary: string;
  /** Carved wood or stone outer table frame */
  frameWood: string;
  /** Hammered brass / bronze / iron trim */
  trimMetal: string;
  /** Center arena medallion & slot inlay accent */
  inlayAccent: string;
  /** Recessed minion slot stone */
  slotBase: string;
  /** Hero pedestal stone */
  pedestalStone: string;
  /** Scene backdrop behind the 16:9 tabletop */
  backdrop: string;
  /** Warm directional key light color */
  sunColor: string;
  sunIntensity: number;
  /** Hemisphere sky/ground fill */
  hemiSky: string;
  hemiGround: string;
  hemiIntensity: number;
  /** Subtle corner accent light (warm candle, magma, sunbeam) */
  accentLightColor: string;
  accentLightIntensity: number;
}

export interface BoardThemeConfig {
  id: BoardThemeId;
  index: number;
  name: string;
  region: string;
  heroClass: HeroClass;
  primaryType: PokemonType;
  trainerName: string;
  signaturePokemonDexId: number;
  terrainPattern: TerrainPattern;
  description: string;
  palette: BoardPalette;
  toys: [CornerToyConfig, CornerToyConfig];
}

export const BOARD_THEMES: readonly BoardThemeConfig[] = [
  {
    id: 'saffron-psychic-gym',
    index: 1,
    name: t('Saffron Psychic Gym'),
    region: 'Kanto — Saffron City',
    heroClass: 'Esper',
    primaryType: 'Psychic',
    trainerName: 'Sabrina',
    signaturePokemonDexId: 150,
    terrainPattern: 'marble-inlay',
    description:
      'Sunlit alabaster and amethyst-veined marble courtyard framed in oiled walnut and engraved brass astrolabe rings.',
    palette: {
      surfacePrimary: '#dfd6cc',
      surfaceSecondary: '#c7b8c9',
      frameWood: '#5c4236',
      trimMetal: '#c59b48',
      inlayAccent: '#8e5ea2',
      slotBase: '#cfc3cf',
      pedestalStone: '#e8dfd5',
      backdrop: '#3d302b',
      sunColor: '#fff2dc',
      sunIntensity: 1.9,
      hemiSky: '#f7ecdf',
      hemiGround: '#7a635a',
      hemiIntensity: 0.9,
      accentLightColor: '#d9a9ff',
      accentLightIntensity: 0.7,
    },
    toys: [
      {
        id: 'saffron-crystals',
        name: t('Floating Psychic Crystals'),
        kind: 'psychic-crystals',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Levitate Amethyst Cluster'),
        primaryColor: '#9b6bb5',
        accentColor: '#d4af5a',
      },
      {
        id: 'saffron-pendulum',
        name: t('Brass Telekinetic Pendulum'),
        kind: 'telekinetic-pendulum',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Swing Astrolabe Pendulum'),
        primaryColor: '#c59b48',
        accentColor: '#7f4f99',
      },
    ],
  },
  {
    id: 'pewter-rock-arena',
    index: 2,
    name: t('Pewter Rock Arena'),
    region: 'Kanto — Pewter City',
    heroClass: 'SteelRock',
    primaryType: 'Rock',
    trainerName: 'Steven',
    signaturePokemonDexId: 376,
    terrainPattern: 'sandstone-cobble',
    description:
      'Sun-baked sandstone dueling pit bordered by rough-hewn granite flagstones and hammered bronze brackets.',
    palette: {
      surfacePrimary: '#cbb38f',
      surfaceSecondary: '#a98e6b',
      frameWood: '#634c38',
      trimMetal: '#b2874c',
      inlayAccent: '#8b6a42',
      slotBase: '#b89f7c',
      pedestalStone: '#d9c6a7',
      backdrop: '#423529',
      sunColor: '#ffefd1',
      sunIntensity: 2.05,
      hemiSky: '#faecd6',
      hemiGround: '#7d674c',
      hemiIntensity: 0.85,
      accentLightColor: '#ffd49b',
      accentLightIntensity: 0.55,
    },
    toys: [
      {
        id: 'pewter-boulders',
        name: t('Granite Boulder Cairn'),
        kind: 'boulder-cairn',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Rattle Boulder Cairn'),
        primaryColor: '#8d7d6a',
        accentColor: '#c7a46b',
      },
      {
        id: 'pewter-pokeball',
        name: t('Rolling Stone Pokéball'),
        kind: 'rolling-pokeball',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Roll Brass Pokéball'),
        primaryColor: '#b84234',
        accentColor: '#e8dfd0',
      },
    ],
  },
  {
    id: 'cinnabar-volcano-caldera',
    index: 3,
    name: t('Cinnabar Volcano Caldera'),
    region: 'Kanto — Cinnabar Island',
    heroClass: 'Fire',
    primaryType: 'Fire',
    trainerName: 'Red',
    signaturePokemonDexId: 6,
    terrainPattern: 'basalt-fissure',
    description:
      'Carved volcanic basalt table with warm amber magma seams, cast-iron corner rivets, and charred oak trim.',
    palette: {
      surfacePrimary: '#63534a',
      surfaceSecondary: '#8c5332',
      frameWood: '#473026',
      trimMetal: '#b8763e',
      inlayAccent: '#d96b27',
      slotBase: '#57463e',
      pedestalStone: '#786256',
      backdrop: '#2f211c',
      sunColor: '#ffe0ba',
      sunIntensity: 1.85,
      hemiSky: '#f0cbb0',
      hemiGround: '#593320',
      hemiIntensity: 0.8,
      accentLightColor: '#ff8a3d',
      accentLightIntensity: 1.1,
    },
    toys: [
      {
        id: 'cinnabar-volcano',
        name: t('Caldera Mini Volcano'),
        kind: 'volcano-cone',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Trigger Volcano Eruption'),
        primaryColor: '#594238',
        accentColor: '#e66e24',
      },
      {
        id: 'cinnabar-brazier',
        name: t('Forged Brass Brazier'),
        kind: 'forge-brazier',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Stoke Ember Brazier'),
        primaryColor: '#9e6232',
        accentColor: '#f29e38',
      },
    ],
  },
  {
    id: 'vermilion-power-plant',
    index: 4,
    name: t('Vermilion Power Plant Court'),
    region: 'Kanto — Vermilion Harbor',
    heroClass: 'Electric',
    primaryType: 'Electric',
    trainerName: 'Surge',
    signaturePokemonDexId: 25,
    terrainPattern: 'riveted-concrete',
    description:
      'Warm brushed concrete yard inlaid with hammered copper busbars, oak cable reels, and vintage brass switchgear.',
    palette: {
      surfacePrimary: '#c8bfb0',
      surfaceSecondary: '#a69d8f',
      frameWood: '#5e4933',
      trimMetal: '#c9933b',
      inlayAccent: '#d6a42b',
      slotBase: '#b5aa99',
      pedestalStone: '#d9d0c1',
      backdrop: '#3a342a',
      sunColor: '#fff4d6',
      sunIntensity: 1.95,
      hemiSky: '#f7efd9',
      hemiGround: '#6e5e46',
      hemiIntensity: 0.85,
      accentLightColor: '#ffcf54',
      accentLightIntensity: 0.8,
    },
    toys: [
      {
        id: 'vermilion-tesla',
        name: t('Copper Spark Coil'),
        kind: 'tesla-coil',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Discharge Copper Arc'),
        primaryColor: '#b87439',
        accentColor: '#f5c742',
      },
      {
        id: 'vermilion-dynamo',
        name: t('Brass Dynamo Crank'),
        kind: 'dynamo-crank',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Spin Generator Flywheel'),
        primaryColor: '#c9933b',
        accentColor: '#6d7a5e',
      },
    ],
  },
  {
    id: 'laverre-fairy-garden',
    index: 5,
    name: t('Laverre Fairy Garden'),
    region: 'Kalos — Laverre City',
    heroClass: 'Fairy',
    primaryType: 'Fairy',
    trainerName: 'Valerie',
    signaturePokemonDexId: 700,
    terrainPattern: 'mossy-limestone',
    description:
      'Cream limestone courtyard laced with clover moss, carved birchwood borders, and rose-gold filigree crests.',
    palette: {
      surfacePrimary: '#e3d9ce',
      surfaceSecondary: '#cfd8c5',
      frameWood: '#7d5f49',
      trimMetal: '#cfa06e',
      inlayAccent: '#cf7d98',
      slotBase: '#d8cec4',
      pedestalStone: '#efe6dc',
      backdrop: '#473c36',
      sunColor: '#fff5e4',
      sunIntensity: 1.95,
      hemiSky: '#fff0eb',
      hemiGround: '#7f7865',
      hemiIntensity: 0.95,
      accentLightColor: '#f5b5cb',
      accentLightIntensity: 0.7,
    },
    toys: [
      {
        id: 'laverre-bloom',
        name: t('Enchanted Fairy Bloom'),
        kind: 'fairy-bloom',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Unfurl Fairy Petals'),
        primaryColor: '#d988a5',
        accentColor: '#f2d080',
      },
      {
        id: 'laverre-gazebo',
        name: t('Ribbon Mushroom Chime'),
        kind: 'ribbon-gazebo',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Spin Ribbon Chime'),
        primaryColor: '#c96f8b',
        accentColor: '#ede0cf',
      },
    ],
  },
  {
    id: 'celadon-rocket-hideout',
    index: 6,
    name: t('Celadon Rocket Hideout'),
    region: 'Kanto — Celadon Basement',
    heroClass: 'DarkPoison',
    primaryType: 'Dark',
    trainerName: 'Giovanni',
    signaturePokemonDexId: 658,
    terrainPattern: 'walnut-slate',
    description:
      'Polished dark slate and mahogany parlor table inlaid with brushed brass trim and mechanical floor-arrow tiles.',
    palette: {
      surfacePrimary: '#7d7570',
      surfaceSecondary: '#5f5754',
      frameWood: '#4a3228',
      trimMetal: '#ba924c',
      inlayAccent: '#a83c3c',
      slotBase: '#6b635e',
      pedestalStone: '#8f8680',
      backdrop: '#2d2420',
      sunColor: '#ffebd0',
      sunIntensity: 1.8,
      hemiSky: '#dfd5cb',
      hemiGround: '#4a3c35',
      hemiIntensity: 0.85,
      accentLightColor: '#e8a256',
      accentLightIntensity: 0.7,
    },
    toys: [
      {
        id: 'celadon-terminal',
        name: t('Retro Rocket Terminal'),
        kind: 'rocket-terminal',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Flip Hideout Switch'),
        primaryColor: '#5c5956',
        accentColor: '#c4453d',
      },
      {
        id: 'celadon-spintile',
        name: t('Mechanical Spin-Tile Pad'),
        kind: 'spin-tile-pad',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Rotate Floor Arrow Gear'),
        primaryColor: '#9e8455',
        accentColor: '#b53f38',
      },
    ],
  },
  {
    id: 'cerulean-water-stadium',
    index: 7,
    name: t('Cerulean Water Stadium'),
    region: 'Kanto — Cerulean City',
    heroClass: 'Water',
    primaryType: 'Water',
    trainerName: 'Misty',
    signaturePokemonDexId: 130,
    terrainPattern: 'travertine-pool',
    description:
      'Sunlit travertine poolside tiles surrounding a shallow turquoise water court bordered by warm teakwood decking.',
    palette: {
      surfacePrimary: '#6ea8ad',
      surfaceSecondary: '#d7cdb8',
      frameWood: '#6e5138',
      trimMetal: '#c7a45c',
      inlayAccent: '#3d828c',
      slotBase: '#85b8bc',
      pedestalStone: '#e2d8c5',
      backdrop: '#304347',
      sunColor: '#fff6e0',
      sunIntensity: 2.0,
      hemiSky: '#eaf6f7',
      hemiGround: '#596b68',
      hemiIntensity: 0.9,
      accentLightColor: '#9be0e8',
      accentLightIntensity: 0.65,
    },
    toys: [
      {
        id: 'cerulean-fountain',
        name: t('Travertine Ripple Fountain'),
        kind: 'water-fountain',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Send Water Ripples'),
        primaryColor: '#d9ceb8',
        accentColor: '#4fa3b0',
      },
      {
        id: 'cerulean-buoy',
        name: t('Floating Pokéball Buoy'),
        kind: 'diving-buoy',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Splash Floating Buoy'),
        primaryColor: '#c94c3d',
        accentColor: '#f0e9dc',
      },
    ],
  },
  {
    id: 'lavender-pokemon-tower',
    index: 8,
    name: t('Lavender Pokémon Tower'),
    region: 'Kanto — Lavender Town',
    heroClass: 'Ghost',
    primaryType: 'Ghost',
    trainerName: 'Agatha',
    signaturePokemonDexId: 94,
    terrainPattern: 'temple-flagstone',
    description:
      'Weathered lavender-grey temple flagstones framed in aged cedar, tarnished antique bronze, and warm candlelit shrines.',
    palette: {
      surfacePrimary: '#9d93a3',
      surfaceSecondary: '#7e7387',
      frameWood: '#4d3d38',
      trimMetal: '#b0915a',
      inlayAccent: '#6f5a87',
      slotBase: '#8d8394',
      pedestalStone: '#b5abc0',
      backdrop: '#2e2933',
      sunColor: '#ffe9cc',
      sunIntensity: 1.7,
      hemiSky: '#dfd6e6',
      hemiGround: '#544a59',
      hemiIntensity: 0.85,
      accentLightColor: '#f5b873',
      accentLightIntensity: 0.9,
    },
    toys: [
      {
        id: 'lavender-lantern',
        name: t('Hanging Ghostly Lantern'),
        kind: 'ghostly-lantern',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Swing Candle Lantern'),
        primaryColor: '#9c7e4c',
        accentColor: '#f2b866',
      },
      {
        id: 'lavender-bell',
        name: t('Temple Bronze Bell'),
        kind: 'shrine-bell',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Chime Shrine Bell'),
        primaryColor: '#8c7249',
        accentColor: '#7f6999',
      },
    ],
  },
  {
    id: 'viridian-ancient-forest',
    index: 9,
    name: t('Viridian Ancient Forest'),
    region: 'Kanto — Viridian Woods',
    heroClass: 'Grass',
    primaryType: 'Grass',
    trainerName: 'Erika',
    signaturePokemonDexId: 3,
    terrainPattern: 'forest-clearing',
    description:
      'Sun-dappled mossy forest clearing paved with stepping stones and enclosed in rough-hewn cedar timbers and brass clasps.',
    palette: {
      surfacePrimary: '#8ca172',
      surfaceSecondary: '#a89677',
      frameWood: '#5c422c',
      trimMetal: '#b89448',
      inlayAccent: '#5f7d46',
      slotBase: '#7d9165',
      pedestalStone: '#c7bda3',
      backdrop: '#2f3828',
      sunColor: '#fff3d4',
      sunIntensity: 1.95,
      hemiSky: '#eff5df',
      hemiGround: '#596343',
      hemiIntensity: 0.9,
      accentLightColor: '#d4e895',
      accentLightIntensity: 0.6,
    },
    toys: [
      {
        id: 'viridian-oak',
        name: t('Swaying Ancient Oak'),
        kind: 'ancient-oak',
        corner: 'top-left',
        position: [-6.6, 0.25, -3.2],
        interactionLabel: t('Rustle Ancient Canopy'),
        primaryColor: '#4e733b',
        accentColor: '#785334',
      },
      {
        id: 'viridian-stump',
        name: t('Mossy Berry Stump'),
        kind: 'berry-stump',
        corner: 'bottom-right',
        position: [6.6, 0.25, 3.2],
        interactionLabel: t('Shake Berry Bush'),
        primaryColor: '#6e4e32',
        accentColor: '#c9534b',
      },
    ],
  },
] as const;

export const BOARD_THEME_MAP: ReadonlyMap<BoardThemeId, BoardThemeConfig> = new Map(
  BOARD_THEMES.map((theme) => [theme.id, theme]),
);

export function getBoardTheme(id: BoardThemeId): BoardThemeConfig {
  const theme = BOARD_THEME_MAP.get(id);
  if (!theme) {
    return BOARD_THEMES[0];
  }
  return theme;
}

export function getBoardArtUrl(id: BoardThemeId): string {
  return `/boards/${id}.webp`;
}

export function getBoardThemeByHeroClass(heroClass: HeroClass): BoardThemeConfig {
  return BOARD_THEMES.find((t) => t.heroClass === heroClass) ?? BOARD_THEMES[0];
}
