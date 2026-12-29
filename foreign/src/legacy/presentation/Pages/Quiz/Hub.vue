<script setup lang="ts">
import { RoutePath } from '../../../../app/router/paths'

import { appPath } from '@/path'
import { Head, Link } from '@/application/navigation'
import AppLayout from '@/Layouts/AppLayout.vue'

import { ArrowRight, Gamepad2, Sparkles } from 'lucide-vue-next'

const modes = [
  {
    id: 'quiz',
    title: 'Quiz',
    description: 'Pick the correct meaning',
    href: `${RoutePath.quiz}?autostart=1`,
  },
  {
    id: 'scramble',
    title: 'Scramble',
    description: 'Rebuild a scrambled word',
    href: RoutePath.scramble,
  },
  {
    id: 'wordle',
    title: 'Wordle',
    description: 'Crack the hidden word',
    href: RoutePath.wordle,
  },
  {
    id: 'hangman',
    title: 'Hangman',
    description: 'Guess before six misses',
    href: RoutePath.hangman,
  },
  {
    id: 'word-search',
    title: 'Word Search',
    description: 'Trace words in the grid',
    href: RoutePath.wordSearch,
  },
] as const
</script>

<template>
  <Head title="Games" />
  <AppLayout title="Games" heading="Games" game-bg>
    <div class="puzzle-hub-body">
      <header class="arcade-hero">
        <div>
          <p class="arcade-eyebrow">
            <Sparkles :size="15" aria-hidden="true" /> Play &amp; learn
          </p>
          <h2>Word <em>Arcade</em></h2>
          <p>Choose a game to train your vocabulary.</p>
        </div>
        <div class="arcade-emblem" aria-hidden="true">
          <Gamepad2 :stroke-width="1.7" />
        </div>
      </header>
      <div class="arcade-section">
        <h3>Choose your game</h3>
        <span>{{ modes.length }} modes</span>
      </div>
      <div class="puzzle-mode-grid">
        <Link
          v-for="(mode, index) in modes"
          :key="mode.id"
          :href="appPath(mode.href)"
          :data-mode="mode.id"
          :style="{ '--order': index }"
          class="puzzle-mode-card puzzle-mode-live"
        >
          <span class="puzzle-mode-thumb" aria-hidden="true">
            <img
              :src="appPath(`/images/puzzle/${mode.id}.svg`)"
              alt=""
              width="400"
              height="300"
            />
            <span class="arcade-shine" />
          </span>
          <span class="puzzle-mode-info">
            <span class="puzzle-mode-title">{{ mode.title }}</span>
            <span class="puzzle-mode-desc">{{ mode.description }}</span>
            <span class="arcade-play"
              >Play <ArrowRight :size="16" aria-hidden="true"
            /></span>
          </span>
        </Link>
      </div>
    </div>
  </AppLayout>
</template>
