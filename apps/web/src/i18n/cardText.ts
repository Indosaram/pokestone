/** Korean wording for the English rules text in the card catalog. */

const KEYWORDS: Record<string, string> = {
  Taunt: '도발',
  'Divine Shield': '천상의 보호막',
  Charge: '돌진',
  Rush: '속공',
  Windfury: '질풍',
  Stealth: '은신',
  Lifesteal: '생명력 흡수',
  Poisonous: '독성',
  Burn: '화상',
  Toxic: '맹독',
  Paralyze: '마비',
  Sleep: '잠듬',
  Confuse: '혼란',
  Battlecry: '전투의 함성',
  Deathrattle: '죽음의 메아리',
  Combo: '연계',
  Secret: '비밀',
  'Choose One': '선택',
};

const FLAVOR: Record<string, string> = {
  'A fierce Flying attacker': '사나운 비행 공격수입니다',
  'A nimble Bug minion': '날쌘 벌레 하수인입니다',
  'A powerhouse Fighting minion': '힘이 넘치는 격투 하수인입니다',
  'A sturdy Fighting brawler': '튼튼한 격투가입니다',
  'An eager Dragon hatchling': '의욕 넘치는 새끼 드래곤입니다',
};

const TARGETS: Record<string, string> = {
  'a target': '대상',
  'all enemies': '모든 적',
  'all enemy minions': '모든 적 하수인',
  'all minions': '모든 하수인',
  'the enemy hero': '적 영웅',
  'your hero': '내 영웅',
  'all friendly characters': '모든 아군',
  'all friendly minions': '모든 아군 하수인',
  'a friendly minion': '아군 하수인 하나',
  'an enemy minion': '적 하수인 하나',
  'a target enemy minion': '적 하수인 하나',
  'a damaged enemy minion': '피해를 입은 적 하수인 하나',
  'an undamaged enemy minion': '피해를 입지 않은 적 하수인 하나',
  'your weapon': '내 무기',
  'an enemy': '적 하나',
  'the target': '그 대상',
  it: '그 하수인',
  them: '그 대상들',
  'a random enemy': '무작위 적 하나',
  'a random enemy minion': '무작위 적 하수인 하나',
};

const NAMES: Record<string, string> = {
  Pichu: '피츄',
  'Poliwag Totem': '발챙이 토템',
  'Horsea Totem': '쏘드라 토템',
  'Flame Fang': '불꽃 송곳니',
  'Iron Blade': '강철 검',
  'Night Blade': '어둠의 칼날',
  'Meteor Hammer': '운석 망치',
  'Thunder Lance': '번개 창',
  'Volt Blade': '전격 검',
  'Hydro Hammer': '물대포 망치',
  Fairy: '페어리',
  Esper: '에스퍼',
  SteelRock: '강철·바위',
};

const TYPES: Record<string, string> = {
  Bug: '벌레',
  Dark: '악',
  Dragon: '드래곤',
  Electric: '전기',
  Fairy: '페어리',
  Fighting: '격투',
  Fire: '불꽃',
  Flying: '비행',
  Ghost: '고스트',
  Grass: '풀',
  Ground: '땅',
  Ice: '얼음',
  Normal: '노말',
  Poison: '독',
  Psychic: '에스퍼',
  Rock: '바위',
  Steel: '강철',
  Water: '물',
};

/** The part of an ongoing ability or a synergy that says when it works. */
const CONDITIONS: Array<[RegExp, (m: RegExpExecArray) => string]> = [
  [/^After you cast a spell, /, () => '주문을 쓸 때마다'],
  [/^After you play another (\w+) Pokemon, /, (m) => `다른 ${TYPES[m[1]]} 포켓몬을 낼 때마다`],
  [/^After another friendly Pokemon evolves, /, () => '다른 아군 포켓몬이 진화할 때마다'],
  [/^After another friendly Pokemon faints, /, () => '다른 아군 포켓몬이 쓰러질 때마다'],
  [/^Whenever this takes damage, /, () => '피해를 받을 때마다'],
  [/^At the end of your turn, /, () => '내 턴이 끝날 때'],
  [/^If you control another (\w+) Pokemon, /, (m) => `다른 ${TYPES[m[1]]} 포켓몬이 있으면`],
  [/^If you have no weapon, /, () => '무기가 없다면'],
  [/^If that kills it, /, () => '그 하수인이 쓰러지면'],
  [/^If it cannot evolve, /, () => '진화할 수 없다면'],
];

const COUNTS: Record<string, string> = { two: '2', three: '3' };

/** Object particle: Sino-Korean digits 2, 4, 5 and 9 end in a vowel, as may a Hangul syllable. */
function withObject(word: string): string {
  const last = word.charCodeAt(word.length - 1);
  const closed =
    last >= 0xac00 && last <= 0xd7a3 ? (last - 0xac00) % 28 !== 0 : !'2459'.includes(word.at(-1)!);
  return word + (closed ? '을' : '를');
}

/** Instrumental particle: words with vowel or ㄹ coda take 로, others take 으로. */
function withInstrumental(word: string): string {
  const last = word.charCodeAt(word.length - 1);
  if (last >= 0xac00 && last <= 0xd7a3) {
    const jong = (last - 0xac00) % 28;
    return word + (jong === 0 || jong === 8 ? '로' : '으로');
  }
  return word + '으로';
}

/** Each verb as it ends a sentence and as it joins the next clause. */
const VERBS = {
  give: ['줍니다', '주고'],
  draw: ['뽑습니다', '뽑고'],
  gain: ['얻습니다', '얻고'],
  take: ['받습니다', '받고'],
  heal: ['회복시킵니다', '회복시키고'],
  freeze: ['빙결시킵니다', '빙결시키고'],
  paralyze: ['마비시킵니다', '마비시키고'],
  confuse: ['혼란시킵니다', '혼란시키고'],
  make: ['만듭니다', '만들고'],
  inflict: ['부여합니다', '부여하고'],
  silence: ['침묵시킵니다', '침묵시키고'],
  destroy: ['처치합니다', '처치하고'],
  summon: ['소환합니다', '소환하고'],
  equip: ['장착합니다', '장착하고'],
  discover: ['발견합니다', '발견하고'],
  cancel: ['상쇄합니다', '상쇄하고'],
  change: ['바꿉니다', '바꾸고'],
  invert: ['반전시킵니다', '반전시키고'],
  negate: ['않습니다', '않고'],
  remove: ['제거합니다', '제거하고'],
  counter: ['무효화합니다', '무효화하고'],
  return: ['되돌립니다', '되돌리고'],
  reduce: ['줄입니다', '줄이고'],
  redirect: ['바꿉니다', '바꾸고'],
  evolve: ['진화시킵니다', '진화시키고'],
} as const;

type Clause = [text: string, verb: keyof typeof VERBS];

const CLAUSES: Array<[RegExp, (m: RegExpExecArray) => Clause]> = [
  [/^deal damage equal to your Armor to (.+)$/i, (m) => [`${TARGETS[m[1]]}에게 내 방어도만큼 피해를`, 'give']],
  [/^deal (\d+) more damage$/i, (m) => [`피해를 ${m[1]} 더`, 'give']],
  [/^(?:deal )?(\d+) damage to (.+)$/i, (m) => [`${TARGETS[m[2]]}에게 피해를 ${m[1]}`, 'give']],
  [/^deal (\d+) damage$/i, (m) => [`피해를 ${m[1]}`, 'give']],
  [/^take (\d+) damage$/i, (m) => [`피해를 ${m[1]}`, 'take']],
  [/^restore (\d+) Health to (.+)$/i, (m) => [`${TARGETS[m[2]]}의 생명력을 ${m[1]}`, 'heal']],
  [/^draw a card$/i, () => ['카드를 1장', 'draw']],
  [/^draw (\d+) cards$/i, (m) => [`카드를 ${m[1]}장`, 'draw']],
  [/^gain (\+\d+\/\+\d+)$/i, (m) => [withObject(m[1]), 'gain']],
  [/^gain \+(\d+) Attack$/i, (m) => [`공격력을 ${m[1]}`, 'gain']],
  [/^gain (\d+) Armor$/i, (m) => [`방어도를 ${m[1]}`, 'gain']],
  [/^gain (\d+) Type Energy$/i, (m) => [`타입 에너지를 ${m[1]}`, 'gain']],
  [/^remove (\d+) Type Energy from the opponent$/i, (m) => [`상대의 타입 에너지를 ${m[1]}`, 'remove']],
  [/^cancel the bonus$/i, () => ['상성 추가 피해를', 'cancel']],
  [/^counter it$/i, () => ['그 주문을', 'counter']],
  [/^redirect the attack to a random other character$/i, () => ['공격 대상을 다른 무작위 캐릭터로', 'redirect']],
  [/^return (.+) to its owner's hand$/i, (m) => [`${withObject(TARGETS[m[1]])} 주인의 손으로`, 'return']],
  [/^reduce its Attack by (\d+)$/i, (m) => [`그 하수인의 공격력을 ${m[1]}`, 'reduce']],
  [/^reduce (.+?)'s Attack by (\d+)$/i, (m) => [`${TARGETS[m[1]]}의 공격력을 ${m[2]}`, 'reduce']],
  [/^evolve (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'evolve']],
  [/^change a minion's type to (\w+)$/i, (m) => [`하수인 하나의 타입을 ${withInstrumental(TYPES[m[1]])}`, 'change']],
  [/^change a friendly minion's type to (\w+)$/i, (m) => [`아군 하수인 하나의 타입을 ${withInstrumental(TYPES[m[1]])}`, 'change']],
  [/^give (.+) Type Guard$/i, (m) => [`${TARGETS[m[1]]}에게 타입 가드를`, 'give']],
  [/^invert type matchups this turn$/i, () => ['이번 턴 동안 타입 상성을', 'invert']],
  [/^friendly minions cannot take Super Effective damage$/i, () => ['아군 하수인은 약점 추가 피해를 받지', 'negate']],
  [/^gain an empty Mana Crystal$/i, () => ['빈 마나 수정을 1개', 'gain']],
  [/^gain (\d+) Mana Crystals? this turn(?: only)?$/i, (m) => [`이번 턴에만 마나 수정을 ${m[1]}개`, 'gain']],
  [/^gain (\d+) Mana Crystals?$/i, (m) => [`마나 수정을 ${m[1]}개`, 'gain']],
  [/^give (.+) (\+\d+\/\+\d+) and Divine Shield$/i, (m) => [`${TARGETS[m[1]]}에게 ${m[2]}와 천상의 보호막을`, 'give']],
  [/^give (.+) (\+\d+\/\+\d+)$/i, (m) => [`${TARGETS[m[1]]}에게 ${withObject(m[2])}`, 'give']],
  [/^give (.+) \+(\d+) Attack$/i, (m) => [`${TARGETS[m[1]]}에게 공격력을 +${m[2]}`, 'give']],
  [/^freeze (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'freeze']],
  [/^burn (.+)$/i, (m) => [`${withObject(TARGETS[m[1]])} 화상 상태로`, 'make']],
  [/^paralyze (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'paralyze']],
  [/^confuse (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'confuse']],
  [/^put (.+) to Sleep$/i, (m) => [`${withObject(TARGETS[m[1]])} 잠듬 상태로`, 'make']],
  [/^inflict Toxic on (.+)$/i, (m) => [`${TARGETS[m[1]]}에게 맹독을`, 'inflict']],
  [/^inflict Toxic$/i, () => ['맹독을', 'inflict']],
  [/^silence (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'silence']],
  [/^destroy an enemy minion with (\d+) or more Attack$/i, (m) => [`공격력이 ${m[1]} 이상인 적 하수인 하나를`, 'destroy']],
  [/^destroy (.+)$/i, (m) => [withObject(TARGETS[m[1]]), 'destroy']],
  [/^summon an? (\d+\/\d+) (.+)$/i, (m) => [`${m[1]} ${withObject(NAMES[m[2]])}`, 'summon']],
  [/^summon a (.+)$/i, (m) => [withObject(NAMES[m[1]]), 'summon']],
  [/^summon (two|three) (\d+\/\d+) Pichu(?:s| tokens)$/i, (m) => [`${m[2]} 피츄를 ${COUNTS[m[1]]}마리`, 'summon']],
  [/^equip a (\d+\/\d+) (.+)$/i, (m) => [`${m[1]} ${withObject(NAMES[m[2]])}`, 'equip']],
  [/^discover a card$/i, () => ['카드를 1장', 'discover']],
  [/^discover an? (\w+) card$/i, (m) => [`${NAMES[m[1]]} 카드를 1장`, 'discover']],
];

const JOIN =
  /, and |, (?=(?:draw|freeze|burn|paralyze|confuse|put|inflict|restore|give|deal|summon|gain|reduce|return|remove|destroy|discover)\b)| and (?=(?:restore|give|draw|deal|summon|gain|freeze|burn|paralyze|confuse|put|inflict|take|reduce|return|remove|destroy|discover|\d+ damage)\b)/i;

function effect(english: string): string {
  for (const [pattern, build] of CONDITIONS) {
    const match = pattern.exec(english);
    if (match) return `${build(match)} ${effect(english.slice(match[0].length))}`;
  }
  const parts = english.split(JOIN);
  return parts
    .map((part, index) => {
      for (const [pattern, build] of CLAUSES) {
        const match = pattern.exec(part);
        if (match) {
          const [text, verb] = build(match);
          return `${text} ${VERBS[verb][index === parts.length - 1 ? 0 : 1]}`;
        }
      }
      return part;
    })
    .join(' ');
}

function sentence(english: string): string {
  if (english in KEYWORDS) return KEYWORDS[english];
  if (english in FLAVOR) return FLAVOR[english];
  const spellDamage = /^Spell Damage (\+\d+)$/.exec(english);
  if (spellDamage) return `주문 공격력 ${spellDamage[1]}`;
  const overload = /^Overload: (\(\d+\))$/.exec(english);
  if (overload) return `과부하: ${overload[1]}`;
  const prefixed = /^(Battlecry|Deathrattle|Combo|Secret|Choose One): (.+)$/.exec(english);
  if (!prefixed) return effect(english);
  const [, keyword, body] = prefixed;
  const secretAttackHero = /^When an enemy attacks your hero, (.+)$/.exec(body);
  const secretAttack = /^When an enemy attacks, (.+)$/.exec(body);
  const secretCastSpell = /^When your opponent casts a spell, (.+)$/.exec(body);
  const secretPlayMinion = /^(?:When|After) your opponent plays a minion, (.+)$/.exec(body);
  const secretSuper = /^When an enemy deals Super Effective damage, (.+)$/.exec(body);
  const secretTaken = /^After a friendly minion takes Super Effective damage, (.+)$/.exec(body);
  const korean = secretAttackHero
    ? `적이 내 영웅을 공격하면 ${effect(secretAttackHero[1])}`
    : secretAttack
      ? `적이 공격하면 ${effect(secretAttack[1])}`
      : secretCastSpell
        ? `상대가 주문을 쓰면 ${effect(secretCastSpell[1])}`
        : secretPlayMinion
          ? `상대가 하수인을 낸 뒤 ${effect(secretPlayMinion[1])}`
          : secretSuper
            ? `적이 약점 피해를 주면 ${effect(secretSuper[1])}`
            : secretTaken
              ? `아군 하수인이 약점 피해를 받은 뒤 ${effect(secretTaken[1])}`
              : body.split('; or ').map(effect).join('. 또는 ');
  return `${KEYWORDS[keyword]}: ${korean}`;
}

export function cardTextToKorean(english: string): string {
  return english
    .replace(/\.$/, '')
    .split('. ')
    .map((part) => `${sentence(part)}.`)
    .join(' ');
}
