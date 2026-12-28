import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ArenaPanel } from '../components/ArenaPanel';
import { TRAINER_PORTRAIT_VERSION } from '../assets/manifest';
import { LeaguePanel } from '../components/LeaguePanel';
import { TowerPanel } from '../components/TowerPanel';
import { LeaderboardPage } from './LeaderboardPage';
import {
  SESSION_TOKEN_STORAGE_KEY,
  hydrateSession,
  resetAuthStore,
} from '../state/authStore';
import type {
  ArenaStatusResponse,
  CosmeticsResponse,
  DailyTowerLeaderboardResponse,
  LeaderboardResponse,
  LeagueStatusResponse,
  TowerStatusResponse,
} from '../state/metaApi';

const MOCK_TOKEN = 'pksess_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa';

function mockJson(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('Meta Progression UI (League, Endless Battle Tower, Unified Leaderboard)', () => {
  beforeEach(() => {
    resetAuthStore();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('LeaguePanel displays Gym Badges, unlocks Elite switch, and invokes onChallengeBoss', () => {
    const onChallengeBoss = vi.fn();
    const status: LeagueStatusResponse = {
      normal_badges: 8,
      elite_badges: 0,
      elite_unlocked: true,
      hall_of_fame_classes: ['fire'],
      hall_of_fame: [],
      bosses: [
        {
          id: 'gym_1_steven',
          order: 1,
          trainer_name: 'Steven',
          title: 'Pewter Iron Leader',
          hero_class: 'steel_rock',
          board_theme: 'pewter-rock-arena',
          badge_key: 'boulder',
          badge_name: 'Boulder Badge',
          is_champion: false,
          normal_gimmick: 'Starts with +5 Armor.',
          elite_gimmick: 'Starts with +10 Armor and +10 Max HP.',
          normal_unlocked: true,
          normal_cleared: true,
          normal_clears: 1,
          normal_best_turns: 7,
          elite_unlocked: true,
          elite_cleared: false,
          elite_clears: 0,
          elite_best_turns: 0,
          normal_first_reward_gold: 120,
          normal_first_reward_dust: 60,
          normal_first_reward_packs: 1,
          elite_first_reward_gold: 200,
          elite_first_reward_dust: 120,
          elite_first_reward_packs: 1,
        },
        {
          id: 'champion_red',
          order: 9,
          trainer_name: 'Champion Red',
          title: 'Indigo League Champion',
          hero_class: 'fire',
          board_theme: 'cinnabar-volcano-caldera',
          badge_key: null,
          badge_name: null,
          is_champion: true,
          normal_gimmick: '40 Max HP and Ember Shot deals 3 damage.',
          elite_gimmick: '50 Max HP, Ember Shot deals 4 damage, and starts with +1 Mana Crystal.',
          normal_unlocked: true,
          normal_cleared: true,
          normal_clears: 1,
          normal_best_turns: 9,
          elite_unlocked: false,
          elite_cleared: false,
          elite_clears: 0,
          elite_best_turns: 0,
          normal_first_reward_gold: 300,
          normal_first_reward_dust: 200,
          normal_first_reward_packs: 2,
          elite_first_reward_gold: 500,
          elite_first_reward_dust: 400,
          elite_first_reward_packs: 3,
        },
      ],
    };

    render(
      <LeaguePanel
        status={status}
        isLoading={false}
        canLaunch={true}
        hasDeck={true}
        onChallengeBoss={onChallengeBoss}
        onNavigateToDeckBuilder={vi.fn()}
      />,
    );

    const championImg = screen.getByTestId('league-boss-champion_red').querySelector('img');
    expect(championImg?.getAttribute('src')).toBe(
      `/ui/trainers/Fire.webp?v=${TRAINER_PORTRAIT_VERSION}`,
    );

    fireEvent.click(screen.getByTestId('league-diff-elite'));
    fireEvent.click(screen.getByTestId('league-boss-gym_1_steven'));
    fireEvent.click(screen.getByTestId('league-challenge-button'));

    expect(onChallengeBoss).toHaveBeenCalledWith('gym_1_steven', 'elite');
  });

  it('TowerPanel handles free run start, 3-pick draft, and Floor 7 Endless Mode choice', () => {
    const onStartRun = vi.fn();
    const onSubmitDraft = vi.fn();
    const onContinueEndless = vi.fn();

    const idleStatus: TowerStatusResponse = {
      active_run: null,
      best_floor: 5,
      total_clears: 0,
      endless_best_floor: 0,
      recent_runs: [],
      relic_catalog: [],
    };

    const { rerender } = render(
      <TowerPanel
        status={idleStatus}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartRun}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={onSubmitDraft}
        onContinueEndless={onContinueEndless}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('tower-class-water'));
    fireEvent.click(screen.getByTestId('tower-start-run-button'));
    expect(onStartRun).toHaveBeenCalledWith('water');

    const draftStatus: TowerStatusResponse = {
      ...idleStatus,
      active_run: {
        id: 77,
        hero_class: 'water',
        status: 'awaiting_draft',
        floor: 2,
        highest_floor_cleared: 2,
        endless_mode: false,
        deck: ['water_01', 'water_02'],
        relics: [],
        pending_draft: {
          cleared_floor: 2,
          milestone_victory_reached: false,
          card_buckets: [
            { title: 'Tempo & Evolution Pack', cards: ['water_01', 'water_02', 'water_03'] },
            { title: 'Ace & Legendary Pack', cards: ['water_14', 'water_11', 'water_12'] },
            { title: 'Wild Synergy Pack', cards: ['water_04', 'neutral_25', 'neutral_01'] },
          ],
          relic_choices: [
            { id: 'leftovers', item_key: 'leftovers', name: 'Leftovers', description: 'Heal 2' },
            { id: 'choice_band', item_key: 'choice_band', name: 'Choice Band', description: '+1 Atk' },
            { id: 'rare_candy', item_key: 'rare_candy', name: 'Rare Candy', description: 'Evolve buff' },
          ],
        },
        wins: 2,
        reward_gold: 0,
        reward_dust: 0,
        next_opponent_name: 'F3 Tower Ace Surge',
        next_opponent_class: 'electric',
        next_opponent_hp: 27,
        next_opponent_theme: 'vermilion-power-plant',
        created_at: 1700000000,
        updated_at: 1700000000,
      },
    };

    rerender(
      <TowerPanel
        status={draftStatus}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartRun}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={onSubmitDraft}
        onContinueEndless={onContinueEndless}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('tower-draft-bucket-1'));
    fireEvent.click(screen.getByTestId('tower-draft-relic-2'));
    fireEvent.click(screen.getByTestId('tower-confirm-draft-button'));
    expect(onSubmitDraft).toHaveBeenCalledWith(77, 1, 2);

    const endlessChoiceStatus: TowerStatusResponse = {
      ...draftStatus,
      active_run: {
        ...draftStatus.active_run!,
        status: 'awaiting_endless_choice',
        floor: 7,
        highest_floor_cleared: 7,
      },
    };

    rerender(
      <TowerPanel
        status={endlessChoiceStatus}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartRun}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={onSubmitDraft}
        onContinueEndless={onContinueEndless}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('tower-enter-endless-button'));
    expect(onContinueEndless).toHaveBeenCalledWith(77);
  });

  it('LeaderboardPage renders PvP Ranked, Battle Tower, and League & Pokédex tabs', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_TOKEN);
    const authFetch = vi.fn().mockResolvedValueOnce(
      mockJson(200, {
        id: 1,
        public_id: 'abc123def456',
        nickname: 'RedChampion',
        starter_class: 'fire',
        gold: 500,
        dust: 300,
        welcome_packs_remaining: 0,
        pity_counter: 4,
        ranked_rp: 1850,
        ranked_wins: 12,
        ranked_losses: 3,
        created_at: 1700000000,
      }),
    );
    await hydrateSession(authFetch as unknown as typeof fetch);

    const boardData: LeaderboardResponse = {
      season_id: '2026-12',
      total_collectible: 218,
      pvp_ranked: [
        {
          rank: 1,
          nickname: 'RedChampion',
          equipped_title: 'indigo_champion',
          starter_class: 'fire',
          rp: 1850,
          peak_rp: 1850,
          tier_id: 'master_ball',
          tier_name: 'Master Ball',
          wins: 12,
          losses: 3,
        },
      ],
      battle_tower: [
        {
          rank: 1,
          nickname: 'RedChampion',
          hero_class: 'fire',
          highest_floor: 11,
          total_clears: 2,
          endless_mode: true,
        },
      ],
      league_masters: [
        {
          rank: 1,
          nickname: 'RedChampion',
          equipped_title: 'indigo_champion',
          starter_class: 'fire',
          badges_count: 8,
          hof_count: 3,
          elite_hof_count: 1,
          pokedex_unique: 142,
        },
      ],
    };

    const dailyData: DailyTowerLeaderboardResponse = {
      daily_key: '2026-12-28',
      entries: [
        {
          rank: 1,
          nickname: 'RedChampion',
          hero_class: 'electric',
          highest_floor: 8,
          wins: 8,
          endless_mode: true,
        },
      ],
    };

    const cosmeticsData: CosmeticsResponse = {
      equipped_title: 'rookie_trainer',
      equipped_card_back: 'classic',
      equipped_partner_dex_id: 6,
      equipped_partner_shiny: false,
      titles: [
        {
          id: 'rookie_trainer',
          kind: 'title',
          name: 'Rookie Trainer',
          requirement: 'Unlocked from the start.',
          unlocked: true,
          equipped: true,
        },
        {
          id: 'indigo_champion',
          kind: 'title',
          name: 'Indigo Champion',
          requirement: 'Defeat Champion Red and enter the Hall of Fame.',
          unlocked: true,
          equipped: false,
        },
      ],
      card_backs: [
        {
          id: 'classic',
          kind: 'card_back',
          name: 'League Classic',
          requirement: 'Standard Indigo League card back.',
          unlocked: true,
          equipped: true,
        },
      ],
      partners: [
        {
          dex_id: 6,
          name: 'Charizard',
          primary_type: 'Fire',
          hero_class: 'fire',
          unlocked: true,
          shiny_unlocked: true,
          equipped: true,
          equipped_shiny: false,
          is_starter_default: true,
        },
        {
          dex_id: 25,
          name: 'Pikachu',
          primary_type: 'Electric',
          hero_class: 'electric',
          unlocked: true,
          shiny_unlocked: false,
          equipped: false,
          equipped_shiny: false,
          is_starter_default: false,
        },
      ],
    };

    const fetchMock = vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith('/api/leaderboard')) return Promise.resolve(mockJson(200, boardData));
      if (url.endsWith('/api/tower/daily-leaderboard')) {
        return Promise.resolve(mockJson(200, dailyData));
      }
      if (url.endsWith('/api/cosmetics')) return Promise.resolve(mockJson(200, cosmeticsData));
      if (url.endsWith('/api/cosmetics/equip')) {
        const body = init?.body ? (JSON.parse(String(init.body)) as Record<string, unknown>) : {};
        const nextDex =
          typeof body.partner_dex_id === 'number'
            ? body.partner_dex_id
            : cosmeticsData.equipped_partner_dex_id;
        const nextShiny =
          typeof body.partner_shiny === 'boolean'
            ? body.partner_shiny
            : cosmeticsData.equipped_partner_shiny;
        return Promise.resolve(
          mockJson(200, {
            ...cosmeticsData,
            equipped_title:
              typeof body.title === 'string' ? body.title : cosmeticsData.equipped_title,
            equipped_partner_dex_id: nextDex,
            equipped_partner_shiny: nextShiny,
            titles: cosmeticsData.titles.map((ti) => ({
              ...ti,
              equipped: ti.id === (typeof body.title === 'string' ? body.title : cosmeticsData.equipped_title),
            })),
            partners: cosmeticsData.partners?.map((p) => ({
              ...p,
              equipped: p.dex_id === nextDex,
              equipped_shiny: p.dex_id === nextDex && Boolean(nextShiny),
            })),
          }),
        );
      }
      return Promise.resolve(mockJson(404, {}));
    });
    render(<LeaderboardPage fetchImpl={fetchMock as unknown as typeof fetch} />);

    await waitFor(() => {
      expect(screen.getByTestId('leaderboard-pvp-table').textContent).toContain('RedChampion');
      expect(screen.getByTestId('leaderboard-pvp-table').textContent).toContain('1850');
      expect(screen.getByTestId('leaderboard-season-badge').textContent).toContain('2026-12');
    });

    fireEvent.click(screen.getByTestId('leaderboard-tab-tower'));
    expect(screen.getByTestId('leaderboard-tower-table').textContent).toContain('∞ F11');

    fireEvent.click(screen.getByTestId('leaderboard-tab-daily'));
    expect(screen.getByTestId('leaderboard-daily-table').textContent).toContain('∞ F8');

    fireEvent.click(screen.getByTestId('leaderboard-tab-league'));
    expect(screen.getByTestId('leaderboard-league-table').textContent).toContain('142/218');

    fireEvent.click(screen.getByTestId('leaderboard-tab-cosmetics'));
    expect(screen.getByTestId('partner-cosmetics-section')).toBeTruthy();
    fireEvent.click(screen.getByTestId('partner-shiny-toggle'));
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledWith(
        '/api/cosmetics/equip',
        expect.objectContaining({
          method: 'POST',
          body: JSON.stringify({ partner_dex_id: 6, partner_shiny: true }),
        }),
      );
    });
    fireEvent.click(screen.getByTestId('equip-partner-25'));
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledWith(
        '/api/cosmetics/equip',
        expect.objectContaining({
          method: 'POST',
          body: JSON.stringify({ partner_dex_id: 25, partner_shiny: false }),
        }),
      );
    });
    fireEvent.click(screen.getByTestId('equip-title-indigo_champion'));
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledWith(
        '/api/cosmetics/equip',
        expect.objectContaining({ method: 'POST' }),
      );
    });
  });

  it('Wave 2 UI: ArenaPanel drafts bundles & launches PvP/AI; LeaguePanel switches to Elite Four; TowerPanel supports Daily Seed & Campfire Forge', () => {
    const onStartArena = vi.fn();
    const onPickArena = vi.fn();
    const onQueueArenaPvp = vi.fn();
    const onStartArenaAi = vi.fn();

    const idleArena: ArenaStatusResponse = {
      active_run: null,
      best_wins: 5,
      seven_win_runs: 0,
      recent_runs: [],
    };

    const { rerender } = render(
      <ArenaPanel
        status={idleArena}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartArena}
        onPickDraft={onPickArena}
        onQueueArenaPvp={onQueueArenaPvp}
        onStartArenaAi={onStartArenaAi}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('arena-class-fire'));
    fireEvent.click(screen.getByTestId('arena-start-run-button'));
    expect(onStartArena).toHaveBeenCalledWith('fire');

    rerender(
      <ArenaPanel
        status={{
          ...idleArena,
          active_run: {
            id: 55,
            hero_class: 'fire',
            status: 'drafting',
            draft_step: 9,
            total_draft_steps: 10,
            choices: [
              { title: 'Legendary Vanguard', cards: ['fire_14', 'fire_01', 'fire_02'] },
              { title: 'Legendary Tactician', cards: ['fire_15', 'fire_03', 'fire_04'] },
              { title: 'Legendary Finisher', cards: ['neutral_50', 'fire_05', 'fire_06'] },
            ],
            deck: Array(27).fill('fire_01'),
            wins: 0,
            losses: 0,
            max_wins: 7,
            max_losses: 3,
            reward_gold: 0,
            reward_dust: 0,
            reward_class_packs: 0,
            created_at: 1700000000,
            updated_at: 1700000000,
          },
        }}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartArena}
        onPickDraft={onPickArena}
        onQueueArenaPvp={onQueueArenaPvp}
        onStartArenaAi={onStartArenaAi}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('arena-draft-option-2'));
    expect(onPickArena).toHaveBeenCalledWith(55, 2);

    rerender(
      <ArenaPanel
        status={{
          ...idleArena,
          active_run: {
            id: 55,
            hero_class: 'fire',
            status: 'ready',
            draft_step: 10,
            total_draft_steps: 10,
            choices: [],
            deck: Array(30).fill('fire_01'),
            wins: 4,
            losses: 1,
            max_wins: 7,
            max_losses: 3,
            reward_gold: 0,
            reward_dust: 0,
            reward_class_packs: 0,
            created_at: 1700000000,
            updated_at: 1700000000,
          },
        }}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartArena}
        onPickDraft={onPickArena}
        onQueueArenaPvp={onQueueArenaPvp}
        onStartArenaAi={onStartArenaAi}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('arena-battle-pvp-button'));
    expect(onQueueArenaPvp).toHaveBeenCalledWith(55);
    fireEvent.click(screen.getByTestId('arena-battle-ai-button'));
    expect(onStartArenaAi).toHaveBeenCalledWith(55);
    cleanup();

    // TowerPanel Daily Seed + Campfire Shiny Forge
    const onStartTower = vi.fn();
    const onSubmitTowerDraft = vi.fn();
    const { rerender: rerenderTower } = render(
      <TowerPanel
        status={{
          active_run: null,
          best_floor: 3,
          total_clears: 0,
          endless_best_floor: 0,
          daily_key_today: '2026-12-28',
          daily_best_floor_today: 2,
          recent_runs: [],
          relic_catalog: [],
        }}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartTower}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={onSubmitTowerDraft}
        onContinueEndless={vi.fn()}
        onAbandonRun={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByTestId('tower-start-daily-button'));
    expect(onStartTower).toHaveBeenCalledWith('fire', 'daily');

    rerenderTower(
      <TowerPanel
        status={{
          active_run: {
            id: 99,
            hero_class: 'fire',
            run_kind: 'daily',
            daily_key: '2026-12-28',
            status: 'awaiting_draft',
            floor: 1,
            highest_floor_cleared: 1,
            endless_mode: false,
            deck: ['fire_01', 'fire_02', 'fire_03', 'fire_04', 'fire_05', 'fire_06', 'fire_07'],
            shiny_indices: [0],
            relics: [],
            pending_draft: {
              cleared_floor: 1,
              milestone_victory_reached: false,
              card_buckets: [
                { title: 'Tempo & Evolution Pack', cards: ['fire_01', 'fire_02', 'fire_03'] },
              ],
              relic_choices: [],
            },
            wins: 1,
            reward_gold: 0,
            reward_dust: 0,
            next_opponent_name: 'F2 Challenger',
            next_opponent_class: 'water',
            next_opponent_hp: 25,
            next_opponent_theme: 'cerulean-water-stadium',
            created_at: 1700000000,
            updated_at: 1700000000,
          },
          best_floor: 3,
          total_clears: 0,
          endless_best_floor: 0,
          recent_runs: [],
          relic_catalog: [],
        }}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartTower}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={onSubmitTowerDraft}
        onContinueEndless={vi.fn()}
        onAbandonRun={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByTestId('tower-camp-forge'));
    fireEvent.click(screen.getByTestId('tower-camp-card-2'));
    fireEvent.click(screen.getByTestId('tower-confirm-draft-button'));
    expect(onSubmitTowerDraft).toHaveBeenCalledWith(99, 0, undefined, 'forge', 2);
    cleanup();

    // LeaguePanel region switcher -> Indigo Elite Four
    const onChallenge = vi.fn();
    render(
      <LeaguePanel
        status={{
          normal_badges: 8,
          elite_badges: 0,
          elite_unlocked: true,
          hall_of_fame_classes: ['fire'],
          hall_of_fame: [],
          bosses: [
            {
              id: 'gym_1_steven',
              region: 'kanto',
              order: 1,
              trainer_name: 'Steven',
              title: 'Pewter Iron Leader',
              hero_class: 'steel_rock',
              board_theme: 'pewter-rock-arena',
              badge_key: 'boulder',
              badge_name: 'Boulder Badge',
              is_champion: false,
              normal_gimmick: 'Starts with +5 Armor.',
              elite_gimmick: 'Starts with +10 Armor and +10 Max HP.',
              normal_unlocked: true,
              normal_cleared: true,
              normal_clears: 1,
              normal_best_turns: 6,
              elite_unlocked: true,
              elite_cleared: false,
              elite_clears: 0,
              elite_best_turns: 0,
              normal_first_reward_gold: 120,
              normal_first_reward_dust: 60,
              normal_first_reward_packs: 1,
              elite_first_reward_gold: 200,
              elite_first_reward_dust: 120,
              elite_first_reward_packs: 1,
            },
            {
              id: 'e4_4_blue',
              region: 'elite_four',
              order: 13,
              trainer_name: 'Master Blue',
              title: 'Inverse Room Grandmaster',
              hero_class: 'esper',
              board_theme: 'saffron-psychic-gym',
              badge_key: null,
              badge_name: null,
              is_champion: true,
              normal_gimmick: 'Permanent Inverse Room (flipped matchups), +12 Max HP, and +2 Type Bursts.',
              elite_gimmick: 'Permanent Inverse Room, +20 Max HP, first card costs 1 less, and +2 Type Bursts.',
              normal_unlocked: true,
              normal_cleared: false,
              normal_clears: 0,
              normal_best_turns: 0,
              elite_unlocked: true,
              elite_cleared: false,
              elite_clears: 0,
              elite_best_turns: 0,
              normal_first_reward_gold: 350,
              normal_first_reward_dust: 250,
              normal_first_reward_packs: 2,
              elite_first_reward_gold: 550,
              elite_first_reward_dust: 450,
              elite_first_reward_packs: 3,
            },
          ],
        }}
        isLoading={false}
        canLaunch={true}
        hasDeck={true}
        onChallengeBoss={onChallenge}
        onNavigateToDeckBuilder={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByTestId('league-region-elite_four'));
    const blueTile = screen.getByTestId('league-boss-e4_4_blue');
    expect(blueTile.querySelector('img')?.getAttribute('src')).toBe(
      `/ui/trainers/Blue.webp?v=${TRAINER_PORTRAIT_VERSION}`,
    );
    fireEvent.click(blueTile);
    fireEvent.click(screen.getByTestId('league-challenge-button'));
    expect(onChallenge).toHaveBeenCalledWith('e4_4_blue', 'normal');
  });

  it('TowerPanel supports 10pt starter team, Shiny Luck preview, Candy mastery upgrades, and draft reroll', () => {
    const onStartRun = vi.fn();
    const onUpgradeMastery = vi.fn();
    const onRerollDraft = vi.fn();

    const metaStatus: TowerStatusResponse = {
      active_run: null,
      best_floor: 7,
      total_clears: 1,
      endless_best_floor: 9,
      recent_runs: [],
      relic_catalog: [],
      starter_budget: 10,
      max_starters: 6,
      total_ribbons: 1,
      total_ribbon_species: 160,
      starter_mastery: [
        {
          card_id: 'fire_01',
          name: 'Charmander',
          dex_id: 4,
          hero_class: 'fire',
          rarity: 'Common',
          cost: 1,
          owned: true,
          golden_owned: false,
          base_points: 2,
          effective_points: 2,
          cost_reductions: 0,
          max_cost_reductions: 1,
          next_cost_reduction_candy: 10,
          candy: 45,
          passive_unlocked: false,
          passive_unlock_candy: 15,
          passive: {
            name: 'Evolution Surge',
            description: 'Evolutions cost 1 less mana and gain +1/+1.',
            effect: { kind: 'evolve_bonus', cost_reduction: 1, bonus_attack: 1, bonus_health: 1 },
          },
          shiny_awaken_candy: 40,
          can_awaken_shiny: true,
          shiny_luck_bonus: 2,
          tower_ribbon: false,
          tower_clears: 0,
        },
        {
          card_id: 'fire_14',
          name: 'Moltres',
          dex_id: 146,
          hero_class: 'fire',
          rarity: 'Legendary',
          cost: 8,
          owned: true,
          golden_owned: true,
          base_points: 6,
          effective_points: 6,
          cost_reductions: 0,
          max_cost_reductions: 2,
          next_cost_reduction_candy: 10,
          candy: 20,
          passive_unlocked: true,
          passive_unlock_candy: 25,
          passive: {
            name: 'Battle Ferocity',
            description: 'All your summoned Pokémon gain +1 Attack.',
            effect: { kind: 'friendly_minion_attack_bonus', amount: 1 },
          },
          shiny_awaken_candy: 100,
          can_awaken_shiny: false,
          shiny_luck_bonus: 3,
          tower_ribbon: true,
          tower_clears: 1,
        },
      ],
    };

    const { rerender } = render(
      <TowerPanel
        status={metaStatus}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartRun}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={vi.fn()}
        onRerollDraft={onRerollDraft}
        onUpgradeMastery={onUpgradeMastery}
        onContinueEndless={vi.fn()}
        onAbandonRun={vi.fn()}
      />,
    );

    // Select Golden Moltres (6pt, +3 Luck -> B) and Charmander (2pt, unribboned -> +1 Class Pack)
    fireEvent.click(screen.getByTestId('tower-starter-fire_14'));
    fireEvent.click(screen.getByTestId('tower-starter-fire_01'));
    expect(screen.getByTestId('tower-luck-preview').textContent).toContain('B');

    // Trigger all 3 Candy mastery upgrades on focused Charmander
    fireEvent.click(screen.getByTestId('tower-upgrade-reduce-cost'));
    expect(onUpgradeMastery).toHaveBeenCalledWith('fire_01', 'reduce_cost');
    fireEvent.click(screen.getByTestId('tower-upgrade-passive'));
    expect(onUpgradeMastery).toHaveBeenCalledWith('fire_01', 'unlock_passive');
    fireEvent.click(screen.getByTestId('tower-upgrade-shiny'));
    expect(onUpgradeMastery).toHaveBeenCalledWith('fire_01', 'awaken_shiny');

    // Launch run with custom starter team
    fireEvent.click(screen.getByTestId('tower-start-run-button'));
    expect(onStartRun).toHaveBeenCalledWith('fire', 'standard', ['fire_14', 'fire_01']);

    // Draft screen: verify Luck Upgrade tier badge and Reroll button
    rerender(
      <TowerPanel
        status={{
          ...metaStatus,
          active_run: {
            id: 501,
            hero_class: 'fire',
            status: 'awaiting_draft',
            floor: 2,
            highest_floor_cleared: 2,
            endless_mode: false,
            deck: ['fire_14', 'fire_01'],
            shiny_indices: [0],
            starters: ['fire_14', 'fire_01'],
            luck_score: 5,
            luck_tier: 'A',
            rerolls_remaining: 2,
            active_starter_passives: [metaStatus.starter_mastery![1].passive],
            relics: [],
            pending_draft: {
              cleared_floor: 2,
              milestone_victory_reached: false,
              reroll_count: 0,
              relic_upgraded_by_luck: true,
              bonus_reroll_granted: true,
              card_buckets: [
                {
                  title: 'Tempo & Evolution Pack',
                  cards: ['fire_01', 'fire_02', 'fire_03'],
                  tier: 'rogue',
                  upgraded_by_luck: true,
                  shiny_slot: 0,
                },
                {
                  title: 'Ace & Legendary Pack',
                  cards: ['fire_14', 'fire_11', 'fire_12'],
                  tier: 'master',
                  upgraded_by_luck: true,
                  shiny_slot: 0,
                },
                {
                  title: 'Wild Synergy Pack',
                  cards: ['fire_04', 'neutral_25', 'neutral_01'],
                  tier: 'poke',
                  upgraded_by_luck: false,
                },
              ],
              relic_choices: [],
            },
            wins: 2,
            reward_gold: 0,
            reward_dust: 0,
            next_opponent_name: 'F3 Tower Ace Surge',
            next_opponent_class: 'electric',
            next_opponent_hp: 27,
            next_opponent_theme: 'vermilion-power-plant',
            created_at: 1700000000,
            updated_at: 1700000000,
          },
        }}
        isLoading={false}
        isBusy={false}
        isConnected={true}
        onStartRun={onStartRun}
        onLaunchFloorBattle={vi.fn()}
        onSubmitDraft={vi.fn()}
        onRerollDraft={onRerollDraft}
        onUpgradeMastery={onUpgradeMastery}
        onContinueEndless={vi.fn()}
        onAbandonRun={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByTestId('tower-reroll-button'));
    expect(onRerollDraft).toHaveBeenCalledWith(501);
  });
});
