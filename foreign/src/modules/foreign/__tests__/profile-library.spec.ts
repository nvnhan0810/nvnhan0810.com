import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { router } from '../../../app/router'
import { RoutePath } from '../../../app/router/paths'
import AppLayout from '../../../legacy/presentation/Layouts/AppLayout.vue'
import Phrases from '../../../legacy/presentation/Pages/Phrases/Index.vue'
import Profile from '../../../legacy/presentation/Pages/Profile/Show.vue'
import Vocab from '../../../legacy/presentation/Pages/Vocab/Index.vue'
import VocabShow from '../../../legacy/presentation/Pages/Vocab/Show.vue'
import ClassifyWordsPage from '../presentation/pages/ClassifyWordsPage.vue'

const route = vi.hoisted(() => ({
  path: '/lookup',
  name: 'lookup',
  fullPath: '/lookup',
}))

vi.mock('vue-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('vue-router')>()),
  useRoute: () => route,
}))

vi.mock('@/application/navigation', async () => {
  const { defineComponent, h } = await import('vue')
  return {
    Head: defineComponent({ setup: () => () => null }),
    Link: defineComponent({
      props: ['href'],
      setup:
        (props, { slots }) =>
        () =>
          h('a', { href: props.href }, slots.default?.()),
    }),
    usePage: () => ({ props: {}, url: route.path }),
    useForm: () => ({
      post: vi.fn(),
      delete: vi.fn(),
      processing: false,
    }),
    router: { visit: vi.fn(), reload: vi.fn() },
  }
})

const layoutGlobal = { stubs: { PullToRefresh: true, Teleport: true } }
const pageLayoutStub = {
  AppLayout: { template: '<div><slot /></div>' },
  Teleport: true,
}

const vocab = {
  id: 12,
  word: 'apple',
  phonetic: '/test/',
  meanings: [
    {
      definition: 'Fruit.',
      examples: ['Eat an apple.'],
      example_translations: { 'Eat an apple.': 'Hãy ăn một quả táo.' },
    },
  ],
  examples: [],
}

const user = { id: 'u1', name: 'Learner', email: 'learner@example.com' }
const emptyStats = {
  vocabulary_count: 0,
  media_count: 0,
  average_score_percent: null,
}

function setPath(path: string) {
  route.path = path
  route.fullPath = path
  route.name = path
}

function navLink(wrapper: VueWrapper, label: string) {
  const link = wrapper
    .findAll('.user-nav a')
    .find((item) => item.text() === label)
  if (!link) throw new Error(`Missing main navigation item: ${label}`)
  return link
}

beforeEach(() => {
  setPath('/lookup')
  Object.defineProperty(window, 'matchMedia', {
    writable: true,
    value: vi.fn().mockImplementation((query: string) => ({
      matches: false,
      media: query,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
      onchange: null,
    })),
  })
  localStorage.clear()
})

describe('main navigation', () => {
  it('lists Lookup, Topics, Listen, Games and Profile in order, without Vocabulary or Phrases', async () => {
    const wrapper = mount(AppLayout, {
      slots: { default: '<p>content</p>' },
      global: layoutGlobal,
    })
    await flushPromises()
    const labels = wrapper.findAll('.user-nav a').map((item) => item.text())
    expect(labels).toEqual(['Lookup', 'Topics', 'Listen', 'Games', 'Profile'])
    expect(wrapper.text()).not.toContain('Vocabulary')
    expect(wrapper.text()).not.toContain('Phrases')
    wrapper.unmount()
  })

  it.each(['/topics', '/topics/food', '/topics/classify'])(
    'marks Topics active on %s',
    async (path) => {
      setPath(path)
      const wrapper = mount(AppLayout, { global: layoutGlobal })
      try {
        await flushPromises()
        const topics = navLink(wrapper, 'Topics')
        expect(topics.attributes('href')).toBe('/topics')
        expect(topics.classes()).toContain('active')
        expect(topics.attributes('aria-current')).toBe('page')
      } finally {
        wrapper.unmount()
      }
    },
  )

  it('resolves the classification URL to the classification page', () => {
    const resolved = router.resolve('/topics/classify')
    expect(resolved.params).toEqual({})
    expect(resolved.matched.at(-1)?.components?.default).toBe(ClassifyWordsPage)
  })

  it.each(['/profile', '/vocab', '/vocab/12', '/phrases'])(
    'marks Profile active on %s',
    async (path) => {
      setPath(path)
      const wrapper = mount(AppLayout, {
        slots: { default: '<p>content</p>' },
        global: layoutGlobal,
      })
      await flushPromises()
      const profile = navLink(wrapper, 'Profile')
      expect(profile.classes()).toContain('active')
      expect(profile.attributes('aria-current')).toBe('page')
      wrapper.unmount()
    },
  )

  it.each(['/', '/quiz'])(
    'does not mark Profile active on %s',
    async (path) => {
      setPath(path)
      const wrapper = mount(AppLayout, {
        slots: { default: '<p>content</p>' },
        global: layoutGlobal,
      })
      await flushPromises()
      expect(navLink(wrapper, 'Profile').classes()).not.toContain('active')
      wrapper.unmount()
    },
  )
})

describe('profile library', () => {
  it('shows a My library section linking to Vocabulary and Phrases even with no data', () => {
    const wrapper = mount(Profile, {
      props: { user, stats: emptyStats, history: [] },
      global: { stubs: pageLayoutStub },
    })
    expect(wrapper.text()).toContain('My library')
    expect(wrapper.get('a[href="/vocab"]').text()).toContain('Vocabulary')
    expect(wrapper.get('a[href="/phrases"]').text()).toContain('Phrases')
    expect(wrapper.text()).toContain('No attempts yet.')
    wrapper.unmount()
  })

  it('keeps stats and attempt history visible', () => {
    const wrapper = mount(Profile, {
      props: {
        user,
        stats: {
          vocabulary_count: 12,
          media_count: 3,
          average_score_percent: 75,
        },
        history: [
          {
            id: 'h1',
            kind: 'quiz',
            title: 'Fruit quiz',
            type: 'quiz',
            score: 4,
            total: 5,
            completed_at: '2026-12-01T00:00:00Z',
          },
        ],
      },
      global: { stubs: pageLayoutStub },
    })
    expect(
      wrapper.findAll('.stat-card .value').map((item) => item.text()),
    ).toEqual(['12', '3', '75%'])
    expect(wrapper.text()).toContain('Fruit quiz')
    expect(wrapper.text()).toContain('4/5')
    wrapper.unmount()
  })
})

describe('library pages back navigation', () => {
  it('Vocabulary list has exactly one back button to /profile', () => {
    const wrapper = mount(Vocab, {
      props: { items: [] },
      global: layoutGlobal,
    })
    const backs = wrapper.findAll('.user-header-back')
    expect(backs).toHaveLength(1)
    expect(backs[0]?.attributes('href')).toBe(RoutePath.profile)
    wrapper.unmount()
  })

  it('Phrases list has exactly one back button to /profile', () => {
    const wrapper = mount(Phrases, {
      props: { items: [] },
      global: layoutGlobal,
    })
    const backs = wrapper.findAll('.user-header-back')
    expect(backs).toHaveLength(1)
    expect(backs[0]?.attributes('href')).toBe(RoutePath.profile)
    wrapper.unmount()
  })

  it('Vocabulary detail has a back button to /vocab', () => {
    const wrapper = mount(VocabShow, {
      props: { vocab },
      global: layoutGlobal,
    })
    const backs = wrapper.findAll('.user-header-back')
    expect(backs).toHaveLength(1)
    expect(backs[0]?.attributes('href')).toBe(RoutePath.vocabulary)
    wrapper.unmount()
  })
})

describe('library URLs', () => {
  it.each([
    [RoutePath.vocabulary, 'vocabulary'],
    [RoutePath.vocabularyDetail.replace(':id', '12'), 'vocabulary-detail'],
    [RoutePath.phrases, 'phrases'],
  ])('%s still resolves to its page without a redirect', (path, name) => {
    const resolved = router.resolve(path)
    expect(resolved.name).toBe(name)
    const record = router.getRoutes().find((item) => item.name === name)
    expect(record).toBeDefined()
    expect(record?.redirect).toBeUndefined()
  })
})
