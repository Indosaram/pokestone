import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QuestHubPage } from './QuestHubPage';
import { resetAuthStore } from '../state/authStore';
import type { QuestHubResponse } from '../state/questApi';

function makeMockHub(overrides: Partial<QuestHubResponse> = {}): QuestHubResponse {
  const nowSec = Math.floor(Date.now() / 1000);
  return {
    gold: 250,
    dust: 120,
    starter_class: 'fire',
    class_pack_tickets: {},
    daily_core: [
      {
        id: 1,
        quest_type: 'play_matches',
        description: 'Play 3 legitimate matches',
        target_count: 3,
        progress: 1,
        reward_gold: 100,
        reward_dust: 0,
        completed: false,
        claimed: false,
      },
    ],
    daily_challenges: [
      {
        id: 11,
        quest_type: 'super_effective_hits',
        description: 'Land 3 Super Effective (x2) hits',
        target_count: 3,
        progress: 1,
        reward_gold: 85,
        reward_dust: 40,
        completed: false,
        claimed: false,
      },
    ],
    daily_rerolls_remaining: 2,
    daily_rerolls_max: 2,
    next_daily_reset_at: nowSec + 3600 * 8,
    week_key: '2026-W53',
    weekly_quests: [
      {
        id: 101,
        week_key: '2026-W53',
        slot_index: 0,
        quest_type: 'weekly_win_matches',
        description: 'Win 8 legitimate matches',
        target_count: 8,
        progress: 8,
        reward_gold: 220,
        reward_dust: 100,
        reward_class_pack_class: null,
        completed: true,
        claimed: false,
      },
      {
        id: 102,
        week_key: '2026-W53',
        slot_index: 1,
        quest_type: 'weekly_evolve',
        description: 'Evolve 10 Pokemon in matches',
        target_count: 10,
        progress: 3,
        reward_gold: 200,
        reward_dust: 100,
        reward_class_pack_class: null,
        completed: false,
        claimed: false,
      },
      {
        id: 103,
        week_key: '2026-W53',
        slot_index: 2,
        quest_type: 'weekly_league_or_tower',
        description: 'Win 5 Pokemon League or Battle Tower battles',
        target_count: 5,
        progress: 2,
        reward_gold: 220,
        reward_dust: 110,
        reward_class_pack_class: 'fire',
        completed: false,
        claimed: false,
      },
    ],
    weekly_chest: {
      week_key: '2026-W53',
      completed_weekly_count: 1,
      required_weekly_count: 3,
      reward_gold: 150,
      reward_dust: 100,
      reward_class_pack_class: 'fire',
      claimable: false,
      claimed: false,
    },
    weekly_rerolls_remaining: 2,
    weekly_rerolls_max: 2,
    next_weekly_reset_at: nowSec + 86400 * 4,
    story_chapters: [
      {
        chapter: 1,
        title: 'Rookie Orientation',
        unlocked: true,
        completed: false,
        steps: [
          {
            id: 'journey_open_welcome',
            chapter: 1,
            step_order: 1,
            title: 'Open a Welcome Pack',
            description: 'Open at least 1 starter Welcome Pack in the Shop.',
            target_count: 1,
            progress: 1,
            reward_gold: 50,
            reward_dust: 30,
            reward_class_packs: 0,
            reward_cosmetic_id: null,
            action_route: 'shop',
            unlocked: true,
            completed: true,
            claimed: false,
            claimable: true,
          },
          {
            id: 'journey_build_deck',
            chapter: 1,
            step_order: 2,
            title: 'Assemble Your Deck',
            description: 'Save or auto-build a legal 30-card deck.',
            target_count: 1,
            progress: 0,
            reward_gold: 50,
            reward_dust: 40,
            reward_class_packs: 0,
            reward_cosmetic_id: null,
            action_route: 'decks',
            unlocked: true,
            completed: false,
            claimed: false,
            claimable: false,
          },
        ],
      },
      {
        chapter: 2,
        title: 'Battle Mechanics',
        unlocked: false,
        completed: false,
        steps: [],
      },
    ],
    achievements: [
      {
        id: 'combat_wins_t1',
        category: 'combat',
        group_id: 'combat_wins',
        tier: 1,
        points: 10,
        title: 'Rising Trainer I',
        description: 'Win 10 legitimate matches.',
        target_count: 10,
        progress: 10,
        reward_gold: 100,
        reward_dust: 50,
        reward_class_pack_class: null,
        reward_cosmetic_id: null,
        completed: true,
        claimed: false,
        claimable: true,
      },
    ],
    achievement_points: 10,
    achievement_points_total: 1000,
    pokedex: {
      unique_owned: 35,
      shiny_unique_owned: 2,
      total_collectible: 247,
      milestones: [
        {
          id: 'dex_30',
          threshold: 30,
          reward_gold: 150,
          reward_dust: 100,
          claimed: false,
          claimable: true,
        },
      ],
    },
    claimable_counts: {
      weekly: 1,
      story: 1,
      achievements: 1,
      pokedex: 1,
      total: 4,
    },
    ...overrides,
  };
}

describe('QuestHubPage', () => {
  beforeEach(() => {
    resetAuthStore();
    window.localStorage.setItem('pokestone.session_token', 'tok_quest_test');
  });

  async function hydrateMockAuth(fetchImpl: typeof fetch) {
    const { hydrateSession } = await import('../state/authStore');
    await hydrateSession(fetchImpl);
  }

  it('renders all 4 sections, supports single claim, claim-all, reroll, and journey Go navigation', async () => {
    let currentHub = makeMockHub();
    const fetchMock = vi.fn().mockImplementation((url: string, init?: RequestInit) => {
      if (url.endsWith('/api/auth/me')) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 1,
              public_id: 'pub_q1',
              nickname: 'AshQuest',
              starter_class: 'fire',
              gold: 250,
              dust: 120,
              welcome_packs_remaining: 7,
              pity_counter: 1,
              claimable_quests_count: 4,
              created_at: 1700000000,
            }),
            { status: 200 },
          ),
        );
      }
      if (url.endsWith('/api/quests') && (!init?.method || init.method === 'GET')) {
        return Promise.resolve(new Response(JSON.stringify(currentHub), { status: 200 }));
      }
      if (url.endsWith('/api/quests/claim')) {
        const body = JSON.parse(String(init?.body ?? '{}')) as { category: string; id: string };
        currentHub = makeMockHub({
          gold: 470,
          dust: 220,
          weekly_quests: currentHub.weekly_quests.map((q) =>
            String(q.id) === body.id ? { ...q, claimed: true } : q,
          ),
          claimable_counts: { weekly: 0, story: 1, achievements: 1, pokedex: 1, total: 3 },
        });
        return Promise.resolve(
          new Response(
            JSON.stringify({
              category: body.category,
              id: body.id,
              rewards: { gold: 220, dust: 100, class_packs: {}, cosmetics: [] },
              gold_balance: 470,
              dust_balance: 220,
              class_pack_tickets: {},
              hub: currentHub,
            }),
            { status: 200 },
          ),
        );
      }
      if (url.endsWith('/api/quests/reroll')) {
        currentHub = makeMockHub({
          weekly_rerolls_remaining: 1,
          weekly_quests: currentHub.weekly_quests.map((q) =>
            q.id === 102
              ? { ...q, quest_type: 'weekly_cast_spells', description: 'Cast 25 spells or secrets', target_count: 25, progress: 0 }
              : q,
          ),
        });
        return Promise.resolve(new Response(JSON.stringify({ hub: currentHub }), { status: 200 }));
      }
      if (url.endsWith('/api/quests/claim-all')) {
        currentHub = makeMockHub({
          gold: 800,
          dust: 400,
          claimable_counts: { weekly: 0, story: 0, achievements: 0, pokedex: 0, total: 0 },
        });
        return Promise.resolve(
          new Response(
            JSON.stringify({
              claimed_count: 3,
              rewards: { gold: 330, dust: 180, class_packs: {}, cosmetics: [] },
              gold_balance: 800,
              dust_balance: 400,
              class_pack_tickets: {},
              hub: currentHub,
            }),
            { status: 200 },
          ),
        );
      }
      return Promise.resolve(new Response('{}', { status: 404 }));
    }) as unknown as typeof fetch;

    await hydrateMockAuth(fetchMock);
    const onNavigate = vi.fn();
    const onOpenCosmetics = vi.fn();

    render(
      <QuestHubPage
        onNavigateAction={onNavigate}
        onOpenCosmetics={onOpenCosmetics}
        fetchImpl={fetchMock}
      />,
    );

    await waitFor(() => {
      expect(screen.getByTestId('quest-panel-daily')).toBeTruthy();
    });
    expect(screen.getByTestId('quest-claim-all-btn')).toBeTruthy();
    expect(screen.getByTestId('daily-core-1')).toBeTruthy();
    expect(screen.getByTestId('hub-challenge-quest-11')).toBeTruthy();

    // Switch to Weekly tab, claim completed weekly quest, and reroll incomplete weekly quest
    fireEvent.click(screen.getByTestId('quest-tab-weekly'));
    expect(screen.getByTestId('weekly-chest-banner')).toBeTruthy();

    fireEvent.click(screen.getByTestId('claim-weekly-101'));
    await waitFor(() => {
      expect(screen.getByTestId('quest-reward-toast')).toBeTruthy();
    });

    fireEvent.click(screen.getByTestId('reroll-weekly-102'));
    await waitFor(() => {
      expect(screen.getByTestId('weekly-rerolls-remaining').textContent).toContain('1/2');
    });

    // Switch to Journey tab and test Go button deep-linking
    fireEvent.click(screen.getByTestId('quest-tab-story'));
    fireEvent.click(screen.getByTestId('go-story-journey_build_deck'));
    expect(onNavigate).toHaveBeenCalledWith('decks');

    // Switch to Achievements -> Collection filter shows Pokédex milestone
    fireEvent.click(screen.getByTestId('quest-tab-achievements'));
    expect(screen.getByTestId('achievement-combat_wins_t1')).toBeTruthy();
    fireEvent.click(screen.getByTestId('ach-filter-collection'));
    expect(screen.getByTestId('quest-pokedex-dex_30')).toBeTruthy();

    // Claim All button clears remaining badges
    fireEvent.click(screen.getByTestId('quest-claim-all-btn'));
    await waitFor(() => {
      expect(screen.queryByTestId('quest-claim-all-btn')).toBeNull();
    });
  });
});
