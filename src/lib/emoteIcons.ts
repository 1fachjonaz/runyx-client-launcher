// One line icon per emote (shop and cosmetic studio).
import {
  Annoyed, Armchair, Flag, Ghost, Gift, Hand, HandMetal, Laugh, Lightbulb, Meh, Music, PartyPopper, PersonStanding, Pointer, RefreshCw, ThumbsUp, Trophy, Waves, Zap, Sparkle, Bot, Disc3, Guitar, Droplets, AudioLines, Bird, Rocket, Music4, Snowflake, Target, TreePine, WandSparkles, Sparkles, Bomb, Clock, Radio, Headphones, AudioWaveform, Piano, Drum, Music2, Flower2, Cherry, Sprout, HandHeart, Sword, Wind, Lamp, Fish, Tornado, Coffee, PawPrint, Atom, Orbit, Star, CircleDot, Moon, Infinity as InfinityIcon, Leaf, Shell, Wine, Megaphone, Crown,
} from "lucide-react";

export const EMOTE_ICONS: Record<string, typeof Hand> = {
  wave: Hand, spin: RefreshCw, dance: Music, sit: Armchair, rock_on: HandMetal, bow: PersonStanding,
  facepalm: Annoyed, point: Pointer, shrug: Meh, salute: Flag, victory: Trophy, cheer: PartyPopper,
  laugh: Laugh, think: Lightbulb, zombie: Ghost, thumbs_up: ThumbsUp,
  floss: Waves, dab: Zap, clap: Sparkle, robot: Bot, disco: Disc3, air_guitar: Guitar, sprinkler: Droplets,
  headbang: AudioLines, chicken: Bird, hype: Rocket,
  santa_dance: Music4, snow_angel: Snowflake, gift_opening: Gift, snowball_throw: Target,
  christmas_celebration: TreePine, reindeer_transformation: WandSparkles, winter_magic: Sparkles, present_explosion: Bomb,
  boombox: Radio, dj_set: Headphones, rock_star: AudioWaveform, piano: Piano, drum_solo: Drum, serenade: Music2,
  petal_dance: Flower2, hanami: Cherry, blossom_bloom: Sprout, sakura_bow: HandHeart, iaido: Sword, fan_dance: Wind,
  lantern_release: Lamp, koi_summon: Fish, blossom_storm: Tornado, tea_ceremony: Coffee, kitsune_spirit: PawPrint,
  tide_wave: Waves, jellyfish_float: Sparkles, summon_the_tide: Tornado, pearl_diver: Shell,
  leaf_dance: Leaf, autumn_breeze: Wind, acorn_toss: Target, forest_magic: WandSparkles, leaf_shower: Leaf, cozy_sit: Coffee,
  the_launch: Rocket, mlb_hype: Megaphone, the_comeback: Crown, new_era: Star,
  midnight_countdown: Clock, firework_celebration: PartyPopper, happy_new_year: Sparkles, year_2027: Star, champagne_celebration: Wine,
  azure_signature: Snowflake,
  cosmic_dance: Atom, galaxy_spin: Orbit, star_summon: Star, black_hole: CircleDot, zero_gravity: Moon, infinity_power: InfinityIcon,
};
