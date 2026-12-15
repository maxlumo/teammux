// The Hub's props in hub-age's page, as reactive state (board #301's RETURN pass hides and shows the page, as App does
// when the person leaves the chat and comes back): `visible` is what the Hub stops and resumes its room's work on.
export const props = $state({ visible: true, mobile: innerWidth < 760 });
