<!--
  Wraps FullCalendar (ADR 0001). It only displays the Occurrences it is given
  and reports user actions; FreeCal owns all state, including which Event is
  selected.
-->
<script lang="ts">
  import { Calendar as FullCalendar, type EventInput } from 'fullcalendar';
  import dayGridPlugin from 'fullcalendar/daygrid';
  import interactionPlugin from 'fullcalendar/interaction';
  import timeGridPlugin from 'fullcalendar/timegrid';
  import classicThemePlugin from 'fullcalendar/themes/classic';
  import 'fullcalendar/skeleton.css';
  // `app.css` points the palette's variables at FreeCal's tokens, so the grid
  // has the window's light and dark colours (spec: "Visual style").
  import 'fullcalendar/themes/classic/theme.css';
  import 'fullcalendar/themes/classic/palette.css';
  import { onDestroy, untrack } from 'svelte';
  import type {
    AccountId,
    Calendar,
    CombinedEventKey,
    EventKind,
    Occurrence,
    RecurrenceId,
    View,
    ShownTimes,
  } from '../core/types';
  import { t, titleText } from '../i18n';
  import { gridTimeFormat } from './clock.svelte';
  import { textColourOn } from './palette';
  import { outlineDue } from './unsent';
  import { firstWeekdayNumber } from './week.svelte';
  import { canEdit, whyReadOnly } from './windowModel.svelte';
  import {
    gridId,
    combinedEventKeyOf,
    recurrenceIdOf,
    rescheduleOfDrop,
    rescheduleOfResize,
    type Reschedule,
  } from './gridDrag';
  import { allDaySpan, plainDateOf, shownTimesOfSelection, type VisibleRange } from './shownTimes';

  interface Props {
    view: View;
    /** The date whose day, week or month is shown. */
    date: Temporal.PlainDate;
    /** The local date that the grid highlights. */
    today: Temporal.PlainDate;
    occurrences: Occurrence[];
    /** For the colours of the Occurrences. */
    calendars: Calendar[];
    /** The Event that is open, which the grid marks. */
    selectedEventKey?: CombinedEventKey;
    /**
     * Which Occurrence of the open Event is open, if it is one of a Recurring
     * Event; without it, all its Occurrences are marked.
     */
    selectedRecurrenceId?: RecurrenceId | null;
    /** The view now shows these dates. */
    onrangechange?: (range: VisibleRange) => void;
    /** The user clicked an empty slot or dragged across a range. */
    onselectslot?: (shownTimes: ShownTimes) => void;
    /** The user clicked an Occurrence: its Event and its `recurrenceId`. */
    onopenevent?: (key: CombinedEventKey, recurrenceId: RecurrenceId | null) => void;
    /** The user clicked a day number or a day's heading. */
    onopenday?: (date: Temporal.PlainDate) => void;
    /**
     * The user dragged an Occurrence to another time or dragged its edge:
     * its Event, its `recurrenceId`, its Event Kind and its new time. If the
     * promise rejects, the Occurrence goes back to where it was.
     */
    onreschedule?: (
      key: CombinedEventKey,
      recurrenceId: RecurrenceId | null,
      kind: EventKind,
      shownTimes: ShownTimes,
    ) => Promise<void>;
    /**
     * The user tried to drag an Occurrence, or its edge, that the grid
     * doesn't offer to move: its Event and its `recurrenceId`. It is
     * reported once per press, and the press doesn't open it.
     */
    onrefusedrag?: (key: CombinedEventKey, recurrenceId: RecurrenceId | null) => void;
    /**
     * The user started (`true`) or ended (`false`) pressing on the grid, as
     * for a drag, a resize or a drag-to-create. Meanwhile the grid holds back
     * a new today, and its owner should hold back moving the view.
     */
    oninteract?: (interacting: boolean) => void;
    /**
     * Holds back a new today as during a press, such as while a dropped
     * Occurrence waits for the user to choose its recurrence scope.
     */
    held?: boolean;
    /**
     * The server Accounts that are Offline: their Occurrences with Unsent
     * Changes get the dashed outline at once, the others only once the
     * change waited a few seconds.
     */
    offlineAccounts?: ReadonlySet<AccountId>;
  }

  /** FullCalendar's names for FreeCal's views. */
  const viewNames = { day: 'timeGridDay', week: 'timeGridWeek', month: 'dayGridMonth' } as const;

  let {
    view,
    date,
    today,
    occurrences,
    calendars,
    selectedEventKey,
    selectedRecurrenceId,
    onrangechange,
    onselectslot,
    onopenevent,
    onopenday,
    onreschedule,
    onrefusedrag,
    oninteract,
    held = false,
    offlineAccounts = new Set(),
  }: Props = $props();

  let element: HTMLDivElement;
  let grid = $state<FullCalendar>();

  /**
   * Whether the user is pressing on the grid. A new grid would drop a drag,
   * a resize or a drag-to-create without a word, so a new today waits.
   */
  let interacting = $state(false);
  let shownToday = $state(untrack(() => today));
  let interactionEnd: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const next = today;
    if (!interacting && !held) shownToday = next;
  });

  function startInteracting() {
    clearTimeout(interactionEnd);
    interactionEnd = undefined;
    if (interacting) return;
    interacting = true;
    oninteract?.(true);
  }

  function endInteracting() {
    if (!interacting || interactionEnd !== undefined) return;
    // After FullCalendar has handled the same release, so that the drop or
    // selection lands on the grid it started on.
    interactionEnd = setTimeout(() => {
      interactionEnd = undefined;
      interacting = false;
      oninteract?.(false);
    });
  }

  onDestroy(() => clearTimeout(interactionEnd));

  /** How far a press moves before it is a drag: FullCalendar's `eventDragMinDistance`. */
  const DRAG_DISTANCE = 5;
  /** A press on an Occurrence the grid doesn't offer to move, until it becomes a drag. */
  let fixedPress: { x: number; y: number; id: string } | undefined;
  /** Whether this press was a refused drag, so that it doesn't open the Occurrence. */
  let refused = false;

  function press(pressed: MouseEvent) {
    startInteracting();
    const fixed = (pressed.target as Element).closest<HTMLElement>('.fixed-event');
    const id = fixed?.dataset.occurrence;
    fixedPress = id === undefined ? undefined : { x: pressed.clientX, y: pressed.clientY, id };
    // Otherwise the refused drag selects the text it crosses; a click still
    // follows.
    if (fixedPress) pressed.preventDefault();
    refused = false;
  }

  function movePressed(moved: MouseEvent) {
    if (!fixedPress) return;
    const distance = Math.hypot(moved.clientX - fixedPress.x, moved.clientY - fixedPress.y);
    if (distance < DRAG_DISTANCE) return;
    const pressedId = fixedPress.id;
    const occurrence = occurrences.find((occurrence) => gridId(occurrence) === pressedId);
    fixedPress = undefined;
    refused = true;
    if (occurrence) onrefusedrag?.(occurrence.combinedEventKey, occurrence.recurrenceId);
  }

  function release() {
    fixedPress = undefined;
    endInteracting();
  }

  /** Counts drags the owner refused, so that the Occurrences are drawn again. */
  let redraws = $state(0);

  function reschedule({ combinedEventKey, recurrenceId, kind, shownTimes }: Reschedule) {
    // The grid may be a new one by the time the core answers, so the
    // Occurrences are drawn again rather than the drag reverted. The owner
    // shows why it refused, unless a dialog it opened is why.
    onreschedule?.(combinedEventKey, recurrenceId, kind, shownTimes).catch(() => redraws++);
  }

  // FullCalendar reads `now` only when it is created, so a new today, once a
  // day, builds a new grid.
  $effect(() => {
    const now = shownToday.toString();
    // The effects below follow changes of these; reading them here only
    // saves the first render a wrong range.
    const initial = untrack(() => ({
      view: viewNames[view],
      date: date.toString(),
      firstDay: firstWeekdayNumber(),
    }));
    const calendar = new FullCalendar(element, {
      plugins: [dayGridPlugin, timeGridPlugin, interactionPlugin, classicThemePlugin],
      // In addition to the theme's classes, which cut titles off without "…".
      eventTitleClass: 'event-title',
      eventClass: 'event-chip',
      // Bars and time-grid chips, filled with their Calendar colour; not the
      // month view's dots.
      blockEventClass: 'event-block',
      initialView: initial.view,
      initialDate: initial.date,
      firstDay: initial.firstDay,
      // A function, because a fixed `now` would run on with the system
      // clock; the core says when the date changes.
      now: () => now,
      headerToolbar: false,
      // Day numbers and day headings open their day; FreeCal decides what
      // that does to the view (spec: "Tracking today").
      navLinks: true,
      navLinkDayClick: (day) => onopenday?.(plainDateOf(day)),
      height: '100%',
      selectable: true,
      // Read-only Occurrences say otherwise (spec: "Event chips stay sparse").
      editable: true,
      eventResizableFromStart: true,
      forceEventDuration: true,
      // Overlapping Occurrences side by side, none hidden behind another.
      slotEventOverlap: false,
      datesSet: (range) =>
        onrangechange?.({ from: plainDateOf(range.start), to: plainDateOf(range.end) }),
      select: (selection) => {
        calendar.unselect();
        onselectslot?.(shownTimesOfSelection(selection.start, selection.end, selection.allDay));
      },
      eventClick: (clicked) => {
        clicked.jsEvent.preventDefault();
        if (refused) return;
        onopenevent?.(combinedEventKeyOf(clicked.event), recurrenceIdOf(clicked.event));
      },
      // For a refused drag, which FullCalendar doesn't report.
      eventDidMount: (mounted) => (mounted.el.dataset.occurrence = mounted.event.id),
      eventDrop: (dropped) => reschedule(rescheduleOfDrop(dropped)),
      eventResize: (resized) => reschedule(rescheduleOfResize(resized)),
    });
    // FullCalendar reports the visible range while it renders. The owner's
    // handler must not become a dependency of this effect.
    untrack(() => calendar.render());
    grid = calendar;
    return () => {
      grid = undefined;
      calendar.destroy();
    };
  });

  $effect(() => {
    const name = viewNames[view];
    const shown = date.toString();
    const calendar = grid;
    untrack(() => calendar?.changeView(name, shown));
  });

  $effect(() => {
    const format = gridTimeFormat();
    const shown = grid;
    untrack(() => {
      shown?.setOption('eventTimeFormat', format);
      shown?.setOption('slotHeaderFormat', format);
    });
  });

  $effect(() => {
    const firstDay = firstWeekdayNumber();
    const shown = grid;
    untrack(() => shown?.setOption('firstDay', firstDay));
  });

  /** When each Occurrence's dashed outline is due, if it has an Unsent Change (spec: "Event chips stay sparse"). */
  const calendarsById = $derived(new Map(calendars.map((calendar) => [calendar.id, calendar])));
  const outlinesDue = $derived(
    occurrences.map((occurrence) => {
      const account = calendarsById.get(occurrence.calendarId)?.accountId;
      return outlineDue(occurrence, account !== undefined && offlineAccounts.has(account));
    }),
  );
  /** Counts the outlines that fell due, so that the Occurrences are drawn again then. */
  let outlinesFallen = $state(0);

  // A timer for the next outline due, so that it appears once the change
  // waited, if it is still unsent then.
  $effect(() => {
    void outlinesFallen;
    const now = Date.now();
    const next = Math.min(
      ...outlinesDue.filter((due): due is number => due !== undefined && due > now),
    );
    if (next === Infinity) return;
    const timer = setTimeout(() => outlinesFallen++, next - now);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    // Draws the Occurrences again after a refused drag, and once an outline
    // fell due.
    redraws;
    void outlinesFallen;
    const now = Date.now();
    // Without a handler there is nothing to tell about a drag.
    const movable = onreschedule !== undefined;
    const timeGrid = view !== 'month';
    const events: EventInput[] = occurrences.map((occurrence, index) => {
      const due = outlinesDue[index];
      const unsent = due !== undefined && due <= now;
      const calendar = calendarsById.get(occurrence.calendarId);
      const colour = calendar?.colour;
      // A timed Occurrence of a day or more goes to the all-day area, so that
      // it doesn't cover the time grid.
      const span = timeGrid ? allDaySpan(occurrence.shownTimes) : undefined;
      const selected =
        occurrence.combinedEventKey === selectedEventKey &&
        (selectedRecurrenceId === undefined || occurrence.recurrenceId === selectedRecurrenceId);
      const editable = movable && canEdit(calendar, occurrence.hasGuests);
      // Dragging it says why it can't move (spec: "Event details").
      const fixed = movable && whyReadOnly(calendar, occurrence.hasGuests) !== undefined;
      return {
        id: gridId(occurrence),
        // Titles are untrusted; FullCalendar draws them as text, never as HTML.
        title: titleText(occurrence.title),
        start: span?.start ?? occurrence.shownTimes.start,
        end: span?.end ?? occurrence.shownTimes.end,
        allDay: span !== undefined || occurrence.shownTimes.kind === 'allDay',
        editable,
        extendedProps: {
          combinedEventKey: occurrence.combinedEventKey,
          shownTimes: occurrence.shownTimes,
          recurrenceId: occurrence.recurrenceId,
          kind: occurrence.kind,
        },
        color: colour,
        contrastColor: colour && textColourOn(colour),
        className: [selected && 'selected-event', fixed && 'fixed-event', unsent && 'unsent-event']
          .filter(Boolean)
          .join(' '),
      };
    });
    const shown = grid;
    untrack(() => shown?.setOption('events', events));
  });
</script>

<svelte:window
  onmousemove={movePressed}
  onmouseup={release}
  ontouchend={endInteracting}
  ontouchcancel={endInteracting}
/>

<!-- The same mouse and touch events FullCalendar starts and ends its drags
     with. While a button is held the window keeps the pointer, so the release
     arrives even outside it. -->
<div
  class="calendar-grid"
  bind:this={element}
  onmousedowncapture={press}
  ontouchstartcapture={startInteracting}
></div>

<style>
  .calendar-grid {
    flex: 1;
    min-height: 0;
  }

  /* Every Event opens its details, so the pointer is a hand over the whole
     chip and its text can't be selected (spec: "Event chips stay sparse"). */
  .calendar-grid :global(.event-chip) {
    cursor: pointer;
    user-select: none;
  }

  /* Filled chips darken on hover, as the theme greys the dots. An overlay on
     the background, not the grey `--hover`, works on any Calendar colour and
     leaves the text and the outlines alone (spec: "Event chips stay
     sparse"). */
  @media (hover: hover) {
    .calendar-grid :global(.event-block:hover) {
      background-image: linear-gradient(rgb(0 0 0 / 15%), rgb(0 0 0 / 15%));
    }
  }

  /* An Occurrence with Unsent Changes: a dashed outline, not a paler colour,
     which would look past or tentative (spec: "Event chips stay sparse").
     The selected Occurrence's solid outline, below, wins. */
  .calendar-grid :global(.unsent-event) {
    outline: 1px dashed var(--foreground);
    outline-offset: 1px;
  }

  .calendar-grid :global(.selected-event) {
    outline: 2px solid var(--foreground);
    outline-offset: 1px;
  }

  .calendar-grid :global(.event-title) {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
</style>
