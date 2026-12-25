import { mount } from 'svelte';
import './lib/theme.css';
import StageApp from './StageApp.svelte';

export default mount(StageApp, { target: document.getElementById('app')! });
