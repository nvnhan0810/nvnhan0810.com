import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import TopicRoadmapPage from '../presentation/pages/TopicRoadmapPage.vue'

vi.mock('../../../app/services', () => ({
  session: {
    settings: { baseUrl: 'https://api.example.test' },
    accessToken: async () => 'test-token',
  },
}))
vi.mock('../../../legacy/application/navigation', () => ({
  Head: defineComponent({ render: () => null }),
}))
vi.mock('../../../legacy/presentation/Layouts/AppLayout.vue', () => ({
  default: defineComponent({ template: '<main><slot /></main>' }),
}))

const topic = 'food'
const topicPath = `/topics/${topic}`
const stepPath = `${topicPath}/steps`
const passed = {
  id: 52,
  number: 1,
  level: 'easy',
  item_count: 8,
  status: 'passed',
  best_score: 84,
  strength: 80,
  needs_review: false,
  attempts: 3,
}
const available = {
  ...passed,
  id: 19,
  number: 2,
  level: 'medium',
  status: 'available',
  best_score: null,
  strength: 10,
  attempts: 1,
}
const locked = {
  ...available,
  id: 34,
  number: 3,
  level: 'hard',
  status: 'locked',
  strength: 0,
  attempts: 0,
}
const roadmap = { topic, progress: 33, steps: [locked, available, passed] }
const getRoadmap = vi.fn<() => Response>()
const unlockHint = 'Pass the previous step to unlock'

enableAutoUnmount(afterEach)
afterEach(() => vi.unstubAllGlobals())

beforeEach(() => {
  getRoadmap.mockReset()
  getRoadmap.mockImplementation(() => Response.json(roadmap))
  vi.stubGlobal('fetch', async (...args: Parameters<typeof fetch>) => {
    const request = new Request(...args)
    const url = new URL(request.url)
    if (
      request.method === 'GET' &&
      url.pathname + url.search === `/foreign${topicPath}`
    ) {
      return getRoadmap()
    }
    throw new Error(`Unexpected request: ${request.method} ${url.pathname}`)
  })
})

async function mountRoadmap() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/topics/:topic', component: TopicRoadmapPage, props: true },
      { path: '/topics/:topic/steps/:id', component: { render: () => null } },
    ],
  })
  await router.push(topicPath)
  const wrapper = mount(RouterView, { global: { plugins: [router] } })
  await flushPromises()
  return wrapper
}

describe('/topics/:topic', () => {
  it('renders every step in number order even when the API returns them out of order', async () => {
    const wrapper = await mountRoadmap()
    expect(getRoadmap).toHaveBeenCalledTimes(1)
    const firstStep = wrapper.get(`a[href="${stepPath}/${passed.id}"]`)
    const secondStep = wrapper.get(`a[href="${stepPath}/${available.id}"]`)
    const lockedHint = wrapper
      .findAll('*')
      .reverse()
      .find((element) => element.text().includes(unlockHint))
    if (!lockedHint) throw new Error('Expected the locked step hint')
    expect(firstStep.element.compareDocumentPosition(secondStep.element)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    )
    expect(secondStep.element.compareDocumentPosition(lockedHint.element)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    )
    expect(lockedHint.element.closest('a')).toBeNull()
  })

  it('links to passed and available steps and explains why the locked step cannot be opened', async () => {
    const wrapper = await mountRoadmap()
    const links = wrapper.findAll(`a[href^="${stepPath}/"]`)
    expect(links.map((link) => link.attributes('href'))).toEqual([
      `${stepPath}/${passed.id}`,
      `${stepPath}/${available.id}`,
    ])
    expect(wrapper.text()).toContain(unlockHint)
  })

  it('omits a score when best_score is null', async () => {
    getRoadmap.mockReturnValueOnce(
      Response.json({ ...roadmap, progress: 25, steps: [available] }),
    )
    const wrapper = await mountRoadmap()
    expect(wrapper.find(`a[href="${stepPath}/${available.id}"]`).exists()).toBe(
      true,
    )
    expect(wrapper.text()).not.toMatch(/\b(?:null|0)\b/i)
  })

  it('shows the not-found state for a topic_not_found response', async () => {
    getRoadmap.mockReturnValueOnce(
      Response.json({ error: 'topic_not_found' }, { status: 404 }),
    )
    const wrapper = await mountRoadmap()
    expect(getRoadmap).toHaveBeenCalledTimes(1)
    expect(wrapper.text()).toContain('Topic not found')
    expect(wrapper.find(`a[href^="${stepPath}/"]`).exists()).toBe(false)
  })
})
