import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import TopicsPage from '../presentation/pages/TopicsPage.vue'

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

const topicsPath = '/topics'
const classifyPath = '/topics/classify'
const apiPath = '/foreign/topics'
const topic = {
  topic: 'daily-life',
  item_count: 24,
  steps_total: 4,
  steps_passed: 3,
  progress: 75,
  needs_review: true,
}
const summary = {
  streak: { current: 7, longest: 12, active_today: false },
  points: 230,
  unclassified_count: 5,
  topics: [topic],
}
const streakReminder = 'Study today to keep your streak'
const getTopics = vi.fn<() => Response>()

enableAutoUnmount(afterEach)
afterEach(() => vi.unstubAllGlobals())

beforeEach(() => {
  getTopics.mockReset()
  getTopics.mockImplementation(() => Response.json(summary))
  vi.stubGlobal('fetch', async (...args: Parameters<typeof fetch>) => {
    const request = new Request(...args)
    const url = new URL(request.url)
    if (request.method === 'GET' && url.pathname + url.search === apiPath) {
      return getTopics()
    }
    throw new Error(`Unexpected request: ${request.method} ${url.pathname}`)
  })
})

async function mountTopics() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: topicsPath, component: TopicsPage },
      { path: classifyPath, component: { render: () => null } },
      { path: '/topics/:topic', component: { render: () => null } },
    ],
  })
  await router.push(topicsPath)
  const wrapper = mount(RouterView, { global: { plugins: [router] } })
  await flushPromises()
  return wrapper
}

describe('/topics', () => {
  it('shows the current streak, longest streak, and total points', async () => {
    const wrapper = await mountTopics()
    expect(getTopics).toHaveBeenCalledTimes(1)
    const expectedStats = [
      ['Current streak', `${summary.streak.current} days`],
      ['Longest streak', `${summary.streak.longest} days`],
      ['Total points', String(summary.points)],
    ]
    const labels = wrapper.findAll('dl dt')
    for (const [label, value] of expectedStats) {
      const term = labels.find((term) => term.text() === label)
      const definition = term?.element.nextElementSibling
      expect(definition?.tagName, label).toBe('DD')
      expect(definition?.textContent?.trim(), label).toBe(value)
    }
  })

  it('links to a readable topic with step completion and progress', async () => {
    const wrapper = await mountTopics()
    const link = wrapper.get(`a[href="${topicsPath}/${topic.topic}"]`)
    expect(link.text()).toMatch(/Daily Life/i)
    expect(wrapper.text()).toMatch(
      new RegExp(
        `\\b${topic.steps_passed}\\s*(?:/|of)\\s*${topic.steps_total}\\b`,
        'i',
      ),
    )
    const progress = wrapper.find('progress, [role="progressbar"]')
    if (progress.exists()) {
      expect(
        progress.attributes('value') ?? progress.attributes('aria-valuenow'),
      ).toBe(String(topic.progress))
    } else {
      expect(wrapper.text()).toMatch(new RegExp(`\\b${topic.progress}\\s*%`))
    }
  })

  it('reminds learners with an active streak to study when they have not studied today', async () => {
    expect((await mountTopics()).text()).toContain(streakReminder)
  })

  it.each([
    { ...summary.streak, active_today: true },
    { ...summary.streak, current: 0 },
  ])('hides the streak reminder for %j', async (streak) => {
    getTopics.mockReturnValueOnce(Response.json({ ...summary, streak }))
    expect((await mountTopics()).text()).not.toContain(streakReminder)
  })

  it.each([true, false])('reflects needs_review=%s', async (needs_review) => {
    getTopics.mockReturnValueOnce(
      Response.json({ ...summary, topics: [{ ...topic, needs_review }] }),
    )
    expect((await mountTopics()).text().includes('Needs review')).toBe(
      needs_review,
    )
  })

  it('shows the unclassified count and links to classification', async () => {
    const wrapper = await mountTopics()
    expect(wrapper.find(`a[href="${classifyPath}"]`).exists()).toBe(true)
    expect(wrapper.text()).toMatch(
      new RegExp(`\\b${summary.unclassified_count}\\b`),
    )
  })

  it('hides the classification banner when every word is classified', async () => {
    getTopics.mockReturnValueOnce(
      Response.json({ ...summary, unclassified_count: 0 }),
    )
    const wrapper = await mountTopics()
    expect(wrapper.find(`a[href="${classifyPath}"]`).exists()).toBe(false)
  })

  it('shows the empty state for a successful response with no topics', async () => {
    getTopics.mockReturnValueOnce(Response.json({ ...summary, topics: [] }))
    expect((await mountTopics()).text()).toContain('No topics yet')
  })

  it('retries a failed request and replaces the error with loaded topics', async () => {
    getTopics.mockReturnValueOnce(
      Response.json({ error: 'topics_unavailable' }, { status: 503 }),
    )
    const wrapper = await mountTopics()
    const retry = wrapper
      .findAll('button')
      .find((button) => button.text() === 'Try again')
    if (!retry) throw new Error('Expected a Try again button')
    expect(getTopics).toHaveBeenCalledTimes(1)

    await retry.trigger('click')
    await flushPromises()

    expect(getTopics).toHaveBeenCalledTimes(2)
    expect(
      wrapper.get(`a[href="${topicsPath}/${topic.topic}"]`).text(),
    ).toMatch(/Daily Life/i)
    expect(wrapper.text()).not.toContain('Try again')
  })
})
