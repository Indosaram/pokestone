// jsdom has no layout, so it leaves scrollIntoView out.
Element.prototype.scrollIntoView = () => {};
